# RustShooter — План 2: запись видео, звук, камера, вкладка «Видео»

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** По Ctrl+Shift+PrtScr выделить область (или весь экран), записать её в MP4 (H.264 + AAC) со звуком микрофона и системы, с паузой, рисованием поверх записи, подсветкой курсора и окном камеры; настройки на вкладке «Видео».

**Architecture:** Кадры монитора приходят из WGC (`windows-capture`, тот же крейт, что для скриншотов). В отдельном потоке записи кадр обрезается до области на CPU (`Frame::buffer_crop`). Если область больше пресета, кадр уменьшается (`fast_image_resize`), переворачивается снизу вверх и уходит в `VideoEncoder::send_frame_buffer` со **своей** меткой времени: часы QPC минус время на паузе. Звук идёт так: WASAPI (микрофон + loopback) → 48 кГц стерео f32 → наш микшер → i16 → `send_audio_buffer`. Метку звука крейт считает по числу сэмплов, поэтому синхронизацию держим сами: досыпаем тишину или выкидываем сэмплы, чтобы сэмплов было ровно «активное время × 48000». Всё, что исключается из записи (рамка области, панель управления), помечено `WDA_EXCLUDEFROMCAPTURE`. Что должно попадать в запись (камера, рисование, подсветка курсора), — обычные окна поверх.

**Tech Stack:** Rust 2024, Slint 1.19, `windows-capture` 2.0.1 (WGC + `VideoEncoder`), `windows` 0.62 (WASAPI `Win32_Media_Audio`, Media Foundation `Win32_Media_MediaFoundation`, `Win32_UI_WindowsAndMessaging`), `fast_image_resize` (новая зависимость: SIMD-уменьшение кадра), `tiny-skia` (рисование подсветки).

**Spec:** `docs/superpowers/specs/2026-12-05-rustshooter-design.md`, раздел «Запись видео» + строки про видео в «Сохранение», «Горячие клавиши», «Трей», «Ограничения».

## Global Constraints

- Видео всегда в файл. Папка по умолчанию — Known Folder Videos + `\RustShooter`. Имя по шаблону — тот же модуль `filename`, шаблон по умолчанию `Видео {YYYY}-{MM}-{DD} {hh}-{mm}-{ss}`, расширение `.mp4`.
- Пресеты качества (макс. ширина × высота, fps, битрейт): HD 1280×720 30 к/с 5 Мбит/с; Full HD 1920×1080 30 к/с 8 Мбит/с (по умолчанию); Full HD+ 1920×1080 60 к/с 12 Мбит/с; 2K 2560×1440 60 к/с 20 Мбит/с; 4K 3840×2160 60 к/с 40 Мбит/с. Область меньше пресета пишется как есть. Больше — уменьшается с сохранением пропорций. Стороны всегда чётные (требование H.264).
- Кодек H.264 (`VideoSettingsSubType::H264`), контейнер MP4, звук AAC 48 кГц стерео 192 кбит/с.
- Хоткеи: запись/стоп `Ctrl+Shift+PrtScr`, пауза `Shift+Pause`, рисование `Ctrl+Shift+D` (уже есть в `Hotkeys`, сейчас отвечают «Будет в следующей версии»).
- Звук: микрофон и системный звук. У каждого — выбор устройства или «Выключено». По умолчанию микрофон — устройство по умолчанию, система — «Выключено».
- Камера по умолчанию «Не подключена». Размер окна S/M/L = 160/240/320 логических px, круг.
- Во время записи никаких тостов поверх области: сообщения выводятся в панели управления.
- Анти-цель: запись не должна заметно грузить CPU в простое. Пока ничего не записывается, ни один поток записи не живёт.
- Коммиты от `Ubronies`, трейлер `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Ничего не пушить.

## Review Focus

1. **Пауза и долгая запись:** после паузы видео и звук не разъезжаются, а время на паузе не попадает в файл. Тесты: `record::clock::tests::paused_time_excluded`, `record::sync::tests::pads_and_drops_to_match_clock` (Task 2).
2. **Область нечётного размера или больше пресета** (например, 1001×555 или 3840×2160 при пресете 1080p): файл открывается, пропорции сохранены. Тест: `record::preset::tests::fit_even_and_scaled` (Task 2).
3. **Звуковое устройство отключили во время записи** (наушники вынули). Запись продолжается с тишиной на этой дорожке, файл не битый. Тест: `record::mix::tests::missing_source_is_silence` (Task 3). Сам обрыв устройства проверяется вручную.
4. **Повторное нажатие хоткея во время выделения или во время записи:** выделение не открывается второй раз, а во время записи хоткей = «Стоп». Тест: `record::state::tests::hotkey_toggles` (Task 5).
5. **Остановка с ошибкой кодировщика** (диск полон, нет H.264-кодека): программа не падает, частичный файл удаляется, сообщение показывается в трее. Тест: `record::tests::failed_finish_removes_file` (Task 4).

---

### Task 0: Спайк — пропускная способность CPU-пути (выбросить после)

Риск: обрезка + уменьшение + переворот + `send_frame_buffer` на CPU может не успевать за 60 к/с.

- [ ] Пример `examples/spike_record.rs`: 10 с WGC монитора под курсором → `buffer_crop` области 1920×1080 → flip → `send_frame_buffer` (H.264, 60 к/с). Второй прогон: весь монитор с уменьшением до 1920×1080 через `fast_image_resize`. Печатать среднее время на кадр, число пропущенных кадров и CPU процесса.
- [ ] Run: `cargo run --release --example spike_record`. Expected: < 8 мс на кадр в обоих прогонах; файл играет в «Кино и ТВ» без рывков.
- [ ] Если не успевает: `Ruling:` — свой GPU-путь (`ID3D11VideoContext` VideoProcessor обрезает и масштабирует, затем MF SinkWriter с `IMFDXGIDeviceManager`). Задачи 4 меняются соответственно. Если успевает — пример удалить, в леджер записать замеры.

### Task 1: Настройки видео

**Files:** Modify `src/settings.rs`, `src/winsys.rs` (Known Folder Videos).

**Interfaces — Produces:**
- `pub enum VideoQuality { Hd720, FullHd30, FullHd60, Qhd60, Uhd60 }` (serde, по умолчанию `FullHd30`).
- `pub enum CamSize { S, M, L }`.
- Поля `Settings`: `video_dir: PathBuf`, `video_name: String`, `video_quality: VideoQuality`, `record_immediately: bool` (true), `mic: Option<String>` (id устройства; `Some("")` = устройство по умолчанию, `None` = выключено; по умолчанию `Some("")`), `system_audio: Option<String>` (по умолчанию `None`), `camera: Option<String>` (None), `cam_size: CamSize` (M), `highlight_cursor: bool` (false), `highlight_clicks: bool` (false), `mute_warning: bool` (true).
- `pub fn known_folder_videos() -> PathBuf`.

- [ ] Тест `settings::tests::video_defaults`: у `Settings::default()` — `video_quality == FullHd30`, `mic == Some(String::new())`, `system_audio == None`, `video_dir` оканчивается на `RustShooter`.
- [ ] Тест `settings::tests::old_json_gets_video_defaults`: JSON из Плана 1 без видео-полей грузится с этими же значениями.
- [ ] RED → реализация (`#[serde(default)]` уже стоит на структуре — проверить) → GREEN → коммит `feat(settings): video options`.

### Task 2: Чистая логика записи: пресет, часы, синхронизация

**Files:** Create `src/record/mod.rs`, `src/record/preset.rs`, `src/record/clock.rs`, `src/record/sync.rs` (lib).

**Interfaces — Produces:**
- `preset::limits(q: VideoQuality) -> (u32, u32, u32, u32)` — макс. ширина, высота, fps, битрейт.
- `preset::fit(area: (u32, u32), q: VideoQuality) -> (u32, u32)` — итоговый размер: не больше пресета, пропорции сохранены, обе стороны чётные, минимум 2×2.
- `clock::Clock` — `new(now: i64)`, `pause(now)`, `resume(now)`, `active(now) -> i64` (тики по 100 нс без пауз), `paused() -> bool`. Время передаётся параметром, чтобы тест не зависел от реальных часов.
- `sync::audio_fix(sent_frames: u64, active_ticks: i64, rate: u32) -> i64` — сколько аудиокадров дописать тишиной (>0) или выкинуть (<0). Порог — 20 мс, чтобы не дёргать на каждом буфере.

- [ ] Тесты:
  - `fit_even_and_scaled`: `fit((1001,555), FullHd30) == (1000,554)`; `fit((3840,2160), FullHd30) == (1920,1080)`; `fit((3440,1440), FullHd30) == (1920,802)` (чётность — округлением вниз); `fit((1,1), Hd720) == (2,2)`.
  - `paused_time_excluded`: старт 0, пауза на 10 000 000, продолжение на 30 000 000 → `active(40_000_000) == 20_000_000`. Двойная пауза не ломает счёт.
  - `pads_and_drops_to_match_clock`: `audio_fix(48_000, 10_000_000, 48_000) == 0`; `audio_fix(40_000, 10_000_000, 48_000) == 8_000`; `audio_fix(50_000, 10_000_000, 48_000) == -2_000`; отставание на 10 мс → 0.
- [ ] RED → реализация → GREEN → коммит `feat(record): presets, pause clock, av sync`.

### Task 3: Звук: WASAPI и микшер

**Files:** Create `src/record/audio.rs` (захват), `src/record/mix.rs` (lib, чистая логика). `Cargo.toml`: `windows` + `Win32_Media_Audio`, `Win32_Media_KernelStreaming`, `Win32_System_Com_StructuredStorage`, `Win32_Devices_FunctionDiscovery`.

**Interfaces — Produces:**
- `mix::mix(mic: Option<&[f32]>, sys: Option<&[f32]>, mic_muted: bool, frames: usize) -> Vec<i16>` — стерео interleaved. Сумма с ограничением в [-1, 1]. Источника нет или он выключен — на его месте тишина. Длина ответа всегда `frames * 2`.
- `mix::level(buf: &[f32]) -> f32` — пиковый уровень (для предупреждения «говорите в выключенный микрофон»).
- `audio::devices(capture: bool) -> Vec<(String, String)>` — id и имя (`eCapture` — микрофоны, `eRender` — для loopback).
- `audio::Source::start(id: &str, loopback: bool) -> Result<Source, String>` — общий режим, `AUTOCONVERTPCM | SRC_DEFAULT_QUALITY` в 48 кГц стерео f32. `Source::read(&mut self, out: &mut Vec<f32>)` забирает накопленное, не блокируется. При ошибке устройства источник становится «пустым» и отдаёт тишину. Пустая строка id = устройство по умолчанию.

- [ ] Тесты `mix`: `sums_and_clips` (0.8 + 0.8 → `i16::MAX`); `missing_source_is_silence` (только mic 0.5 → 16383 на обоих каналах; оба `None` → нули нужной длины); `muted_mic_not_mixed`; `level_is_peak`.
- [ ] Ручная проверка: пример `examples/rec_audio.rs` пишет 5 с микрофона и системного звука в WAV (`hound` не тянуть: заголовок WAV — 44 байта руками). Прослушать. Пример удалить после проверки.
- [ ] Коммит `feat(record): wasapi capture and mixer`.

### Task 4: Движок записи

**Files:** Create `src/record/engine.rs` (бинарник: WGC + кодировщик). Modify `Cargo.toml` (+`fast_image_resize`).

**Interfaces:**
- Consumes: `preset::fit/limits`, `Clock`, `audio_fix`, `mix`, `audio::Source`.
- Produces: `pub struct Recording` — `start(mon: &MonitorInfo, area: Rect, s: &Settings, path: PathBuf) -> Result<Recording, String>`, `pause()`, `resume()`, `set_mic_muted(bool)`, `mic_level() -> f32`, `elapsed() -> Duration` (активное время), `stop(self) -> Result<PathBuf, String>`.
- Внутри два потока. Поток кадров — колбэк WGC `on_frame_arrived`: пропускает кадры чаще fps пресета и все кадры на паузе. Остальные: `buffer_crop` → resize, если нужно → flip → `send_frame_buffer(buf, clock.active(qpc))`. Поток звука: каждые 10 мс читает источники, микширует, применяет `audio_fix` и вызывает `send_audio_buffer`, на паузе ничего не шлёт. Энкодер общий, под `Mutex`.
- WGC: `CursorCaptureSettings` по `show_cursor`, `DrawBorderSettings::WithoutBorder` (жёлтой рамки нет).

- [ ] Тест `record::tests::failed_finish_removes_file`: вынести `finish_or_cleanup(r: Result<(), String>, path: &Path) -> Result<PathBuf, String>`. На `Err` временный файл удаляется и ошибка возвращается; на `Ok` возвращается путь. Тест работает с файлом во `tempfile`.
- [ ] Ручная проверка: временный пункт трея «Тест записи 5 с» — весь монитор, потом пункт убрать. Файл играет, звук совпадает с видео (хлопок в ладоши в кадре).
- [ ] Коммит `feat(record): capture engine`.

### Task 5: Поток «хоткей → выделение → запись» и панель управления

**Files:** Create `src/record_ui.rs`, `ui/record.slint` (окна `RecordPanel`, `RecordFrame`). Modify `src/flow.rs`, `src/overlay.rs` (режим `Mode::Record`: выделение без редактора; правая кнопка → «Весь экран»), `src/main.rs` (трей «Записать видео», клик трея `Video`, панель выбора кнопка 1), `ui/app.slint` (экспорт).

**Interfaces — Produces:**
- `record::state::next(state: RecState, a: Action) -> Effect`, где `RecState { Idle, Selecting, Recording, Paused }` и `Effect { OpenSelect, Stop, Pause, Resume, ToggleDraw, Ignore }` — чистая логика хоткеев.
- `record_ui::start(mon, area)`, `record_ui::on_action(Action)`.
- `RecordFrame` — пунктирная рамка вокруг области, сквозная для кликов (`WS_EX_TRANSPARENT | WS_EX_LAYERED`), `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`.
- `RecordPanel` — под областью (если не влезает, то над ней или внутри — правило угла как у редактора в Плане 1). Кнопки: Стоп, Пауза/Продолжить, микрофон вкл/выкл, рисование. Таймер `мм:сс` обновляется раз в 500 мс. Строка сообщения: «Вы говорите, а микрофон выключен», ошибки. Окно перетаскивается, `WDA_EXCLUDEFROMCAPTURE`.
- `record_immediately == false` — на панели сначала только «Старт» и «Отмена».
- Стоп: файл по шаблону в `video_dir`, тост «Видео сохранено» с путём; клик по тосту открывает папку с выделенным файлом (`/select,`).
- Предупреждение о мьюте: `mute_warning` и микрофон заглушён, а `mic_level() > 0.1` дольше 1 с подряд.

- [ ] Тест `record::state::tests::hotkey_toggles`: Idle+Record→OpenSelect; Selecting+Record→Ignore; Recording+Record→Stop; Recording+Pause→Pause; Paused+Pause→Resume; Idle+Pause→Ignore; Recording+Draw→ToggleDraw.
- [ ] Тест `record_ui::tests::panel_below_or_inside` — чистая функция размещения панели: снизу, если влезает, иначе сверху, иначе внутри.
- [ ] Ручная проверка: выделение → запись → пауза → продолжить → стоп. Рамка и панель не попали в видео, файл в папке, тост открывает папку.
- [ ] Коммит `feat(record): hotkey flow and control panel`.

### Task 6: Рисование поверх записи

**Files:** Modify `ui/record.slint` (окно `DrawLayer`), `src/record_ui.rs`.

- `DrawLayer` — прозрачное окно поверх области, попадает в запись. Включено: принимает мышь, карандаш цветом и толщиной из `Settings.color`/`thickness`, Ctrl+Z отменяет штрих. Выключено: окно скрыто, штрихи стираются (`Ruling` при выполнении, если Rusty не скажет иначе). Штрихи — `Path` в Slint, не растр.
- Переключение: кнопка на панели и `Ctrl+Shift+D`.
- [ ] Ручная проверка: штрихи видны в видео, при выключенном рисовании клики проходят в окна под областью. Если прозрачное окно Slint не даёт сквозную прозрачность на femtovg — `Ruling` и окно на Win32 + tiny-skia (как подсветка в Task 7).
- [ ] Коммит `feat(record): draw over recording`.

### Task 7: Подсветка курсора и кликов

**Files:** Create `src/record/highlight.rs`. Modify `src/hotkeys.rs` (из хука мыши — событие клика для подсветки, только пока идёт запись).

- Окно Win32 `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE`, 96×96 физ. px, ходит за курсором (таймер 16 мс, только пока запись). Рисуется через tiny-skia → `UpdateLayeredWindow`: полупрозрачный жёлтый круг. На клик — расширяющееся кольцо 300 мс (единственная анимация в программе, она идёт в видео, а не в интерфейс).
- `highlight::ring(t: f32) -> (f32 /*радиус*/, f32 /*альфа*/)` — чистая функция.
- [ ] Тест `ring_grows_and_fades`: `ring(0.0) == (12.0, 1.0)`, `ring(1.0) == (44.0, 0.0)`, монотонно.
- [ ] Ручная проверка: круг и волны видны в видео, клики проходят насквозь.
- [ ] Коммит `feat(record): cursor and click highlight`.

### Task 8: Камера

**Files:** Create `src/record/camera.rs`, окно `CameraBubble` в `ui/record.slint`. `Cargo.toml`: `Win32_Media_MediaFoundation`.

- `camera::devices() -> Vec<(String, String)>` (`MFEnumDeviceSources`, symbolic link + имя).
- `camera::Camera::start(id, on_frame: impl Fn(RgbaImage) + Send) -> Result<Camera, String>` — Source Reader, `MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING`, выход RGB32, ближайший к 640×480 режим, свой поток. Каждый кадр → `invoke_from_event_loop` → картинка окна. Окно круглое (`clip` + `border-radius`), перетаскивается, размер по `cam_size`. Показывается на время записи, если `camera` выбрана.
- [ ] Тест `camera::tests::bgrx_to_rgba` — конвертация строки RGB32 (BGRX, сверху вниз) в RGBA.
- [ ] Ручная проверка: круг с камерой в видео. Камера занята другой программой — сообщение в панели, запись идёт без камеры.
- [ ] Коммит `feat(record): webcam bubble`.

### Task 9: Вкладка «Видео» в настройках

**Files:** Modify `ui/settings.slint` (`VideoPage` вместо заглушки на `page == 3`, свойства в `Cfg`), `src/settings_ui.rs` (`fill`/`read`, списки устройств).

- Карточки:
  - «Запись»: качество (ComboBox из 5 пресетов), «Начинать запись сразу после выделения».
  - «Звук»: микрофон (ComboBox: «Выключено», «По умолчанию», устройства), системный звук (то же из устройств вывода), «Уведомлять, если я говорю с выключенным микрофоном».
  - «Камера»: устройство («Не подключена» + список), размер S/M/L (Segmented).
  - «Курсор»: подсвечивать курсор, подсвечивать клики.
  - «Сохранение»: папка (как у скриншотов, «Обзор…») и шаблон имени (тот же `NameDialog`, превью с расширением `.mp4`).
- Списки устройств перечитываются при каждом открытии вкладки.
- [ ] Тест `settings_ui::tests::device_choice_roundtrip`: «Выключено» ↔ `None`, «По умолчанию» ↔ `Some("")`, устройство ↔ `Some(id)`. Пропавшее устройство отображается как «По умолчанию».
- [ ] Ручная проверка через скриншот окна по HWND: тёмная и светлая тема, Mica.
- [ ] Коммит `feat(settings): video page`.

### Task 10: README, сборка, финальная проверка

- [ ] README: раздел «Запись видео» (хоткеи, пресеты, звук, камера), убрать «будет в следующей версии». THIRD_PARTY.md: `fast_image_resize`.
- [ ] Удалить из трея и меню все заглушки «Будет в следующей версии», которые относятся к видео.
- [ ] `cargo test` зелёный, `cargo build --release`, exe в `dist`, запуск.
- [ ] Коммит `docs: video in README`.
