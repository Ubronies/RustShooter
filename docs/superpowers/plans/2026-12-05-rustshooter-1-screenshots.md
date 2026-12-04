# RustShooter — План 1: фундамент + скриншоты с редактором

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Программа в трее, которая по PrtScr замораживает монитор под курсором, даёт выделить область, разметить её в редакторе и отдать результат в буфер, файл или на печать; плюс настройки «Общие», «Горячие клавиши», «Скриншоты».

**Architecture:** Один процесс Rust + Slint. Скриншоты снимаются через DXGI Desktop Duplication (`windows-capture`) в `image::RgbaImage`. Оверлей — по одному окну Slint на каждый замороженный монитор. Пометки хранятся списком фигур (`Vec<Shape>`) и рисуются одним растеризатором (`tiny-skia` + `ab_glyph`) и для превью, и для экспорта, чтобы картинка на экране и в файле совпадали пиксель в пиксель. Каркас (трей, единственный экземпляр, тема, контролы) переносится из `D:\Claude\Project\NetRusty`.

**Tech Stack:** Rust 1.100 (edition 2024), Slint 1.19 (`backend-winit`, `renderer-software`), `windows-capture` 2.0.1, `windows` 0.101 / `windows-sys` 0.59, `image` 0.25, `arboard` 3, `tiny-skia`, `ab_glyph`, `serde`/`serde_json`, `chrono`, `rfd` (диалоги файлов/папок), `winresource`.

**Spec:** `docs/superpowers/specs/2026-12-05-rustshooter-design.md`

**Следующие планы:** План 2 — видео + камера + звук + вкладка «Видео». План 3 — история, «О программе», обновления с GitHub (перенос `NetRusty/src/update.rs`).

## Global Constraints

- Только Windows 10 2004+ / Windows 11. Процесс per-monitor DPI aware v2 (манифест).
- Интерфейс только на русском.
- Никаких сетевых запросов в этом плане.
- Настройки: `%APPDATA%\RustShooter\settings.json`.
- Папка скриншотов по умолчанию: Known Folder Pictures + `\RustShooter`.
- Хоткеи по умолчанию: область `PrtScr`, окно `Alt+PrtScr`, монитор `Shift+PrtScr`, рабочий стол `Ctrl+PrtScr`, запись/стоп `Ctrl+Shift+PrtScr`, пауза `Shift+Pause`, рисование `Ctrl+Shift+D`.
- Форматы: PNG (по умолчанию), JPEG (качество 50–100, по умолчанию 90), WebP lossless.
- Без теней у объектов, без звука при снимке.
- Коммиты от `Ubronies`, с трейлером `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Ручную проверку настроек и истории делать при запуске exe из Проводника: при запуске из сессии Claude AppData виртуализируется в MSIX-пакет Claude.

## Review Focus

1. **Два монитора с разным масштабом (100% + 150%):** рамка выделения и итоговый скрин совпадают по пикселям, без сдвига и размытия. Тест: `capture::tests::virtual_to_monitor_px_scaled` (Task 4).
2. **Монитор под курсором отключили или переставили между запусками:** запомненная область (`remember_area`) не должна выходить за пределы монитора. Тест: `settings::tests::remembered_area_clamped` (Task 2).
3. **Шаблон имени даёт пустое имя или недопустимые символы** (например, `{w}` у окна с заголовком `a:b/c`): имя очищается, пустое заменяется на `Скриншот`, существующий файл не перезаписывается. Тесты: `filename::tests::sanitizes_window_title`, `filename::tests::empty_falls_back`, `filename::tests::no_overwrite` (Task 3).
4. **PrtScr уже занят Windows (Ножницы) или другой программой:** `RegisterHotKey` возвращает ошибку. Поле хоткея подсвечивается, программа не падает. Тест: `hotkeys::tests::register_conflict_reports` (Task 5).
5. **Битый или старый `settings.json`** (неизвестные поля, нет полей): загружаются значения по умолчанию для недостающего, файл не теряется. Тест: `settings::tests::partial_json_uses_defaults` (Task 2).

---

### Task 0: Спайк — захват полноэкранной игры (выбросить после)

Главный риск из спеки. Проверить до всего остального.

**Files:**
- Create: `spike/capture-game/` (отдельный cargo-проект, в основной код не идёт)

- [ ] **Step 1:** Консольная утилита: через 5 с после старта снимает монитор под курсором двумя способами — `DxgiDuplicationApi` и WGC (`GraphicsCaptureApiHandler`, один кадр) — и сохраняет `dxgi.png` и `wgc.png`.
- [ ] **Step 2:** Rusty запускает её, переключается в BF6 или Helldivers 2 в полноэкранном режиме и ждёт.
- [ ] **Step 3:** Проверить: оба PNG не чёрные, игра не свернулась. Записать результат в `docs/superpowers/specs/2026-12-05-rustshooter-design.md` (раздел «Ограничения»): какой API работает в эксклюзивном полноэкранном режиме.
- [ ] **Step 4:** Если DXGI даёт чёрный кадр, а WGC нет, в Task 4 заменить DXGI на WGC с одним кадром. Если чёрные оба — остановиться и обсудить с Rusty.

---

### Task 1: Каркас: exe, иконка, трей, единственный экземпляр

**Files:**
- Create: `Cargo.toml`, `build.rs`, `app.manifest`, `src/main.rs`, `src/lib.rs`, `src/tray.rs`, `ui/app.slint`, `ui/theme.slint`, `ui/controls.slint`, `scripts/make_ico.py`, `ui/assets/icon.ico`, `ui/assets/icon.png`, `ui/assets/tray-dark.ico`, `ui/assets/tray-light.ico`
- Перенести из NetRusty: `src/app/tray.rs` → `src/tray.rs`, `ui/theme.slint`, `ui/controls.slint`, схему `build.rs`.

**Interfaces:**
- Produces: `tray::single() -> bool`, `tray::install(menu: TrayMenu, on_click: impl Fn())`, `tray::toast(title: &str, text: &str)`, `tray::remove()`; `enum TrayCmd { Screenshot, Video, History, ToggleSilent, Settings, About, CheckUpdates, Quit }`.

- [ ] **Step 1:** `scripts/make_ico.py` (Pillow): `icon.ico` с размерами 16/24/32 из `assets/tray-light.png`, перекрашенного в `#6A93AE` (синий из логотипа), и 48/256 из `assets/icon.png`. Отдельно `tray-dark.ico` и `tray-light.ico` (16/24/32/48). Запустить, закоммитить результат.
- [ ] **Step 2:** `Cargo.toml` с зависимостями из Tech Stack, `[profile.release] lto = true, codegen-units = 1`. `build.rs` по схеме NetRusty плюс `app.manifest` (PerMonitorV2, Common Controls v6).
- [ ] **Step 3:** Перенести трей из NetRusty. Меню ПКМ в порядке: Сделать скриншот (`PrtScr`), Записать видео (`Ctrl+Shift+PrtScr`), —, История, Тихий режим (галочка), Настройки, О программе, Проверить обновления, —, Выход. Пункты для планов 2 и 3 показывают тост «Будет в следующей версии». Иконка трея выбирается по `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\SystemUsesLightTheme` (1 → `tray-light`, 0 → `tray-dark`) и обновляется на `WM_SETTINGCHANGE`.
- [ ] **Step 4:** Второй запуск exe: открывает настройки у первого экземпляра и выходит (как в NetRusty).
- [ ] **Step 5:** Проверить: `cargo build --release` проходит, exe показывает иконку в Проводнике и в трее, второй запуск не создаёт второй значок.
- [ ] **Step 6:** Commit `feat: skeleton, tray, single instance, icons`.

---

### Task 2: Настройки

**Files:**
- Create: `src/settings.rs`, `src/winsys.rs`
- Test: `src/settings.rs` (модуль `tests`)

**Interfaces:**
- Produces:
```rust
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Settings {
    pub silent: bool,                  // false
    pub silent_auto_fullscreen: bool,  // true
    pub autostart: bool,               // true
    pub check_updates: bool,           // true
    pub tray_click: TrayClick,         // ShowPanel
    pub hotkeys: Hotkeys,              // значения из Global Constraints
    pub mouse_both_screenshot: bool,   // false
    pub mouse_both_video: bool,        // false
    pub also_save_file: bool,          // false
    pub shots_dir: PathBuf,            // Pictures\RustShooter
    pub shot_name: String,             // "Скриншот {YYYY}-{MM}-{DD} {hh}-{mm}-{ss}"
    pub format: ImageFormat,           // Png
    pub jpeg_quality: u8,              // 90, clamp 50..=100
    pub always_editor: bool,           // true
    pub remember_area: bool,           // false
    pub last_area: Option<Area>,       // None
    pub last_tool: Tool,               // Arrow
    pub thickness: u8,                 // 4, clamp 1..=20
    pub color: u32,                    // 0xE5483B (красный, как у оригинала)
    pub show_cursor: bool,             // true
}
pub enum TrayClick { ShowPanel, Region, Video }
pub enum ImageFormat { Png, Jpeg, Webp }
pub struct Hotkeys { pub region: String, pub window: String, pub monitor: String, pub desktop: String, pub record: String, pub pause: String, pub draw: String }
pub struct Area { pub monitor: String /* device name */, pub x: i32, pub y: i32, pub w: u32, pub h: u32 }
impl Settings { pub fn load() -> Settings; pub fn save(&self) -> io::Result<()>; pub fn load_from(p: &Path) -> Settings; pub fn save_to(&self, p: &Path) -> io::Result<()> }
impl Area { pub fn clamp_to(&self, mon_w: u32, mon_h: u32) -> Option<Area> }
// winsys.rs
pub fn known_folder_pictures() -> PathBuf;
pub fn known_folder_videos() -> PathBuf;
pub fn set_autostart(on: bool) -> io::Result<()>;   // HKCU\Software\Microsoft\Windows\CurrentVersion\Run, значение "RustShooter"
pub fn snipping_prtscr_enabled() -> bool;           // HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled == 1
pub fn disable_snipping_prtscr() -> io::Result<()>; // пишет DWORD 0
```
`Tool` определяется в Task 7; здесь объявить в `src/editor/mod.rs` заглушкой с вариантом `Arrow` и `#[derive(Serialize, Deserialize)]`.

- [ ] **Step 1: Тесты**
```rust
#[test] fn roundtrip() { let d = tempdir(); let mut s = Settings::default(); s.jpeg_quality = 75; s.save_to(&d.join("s.json")).unwrap(); assert_eq!(Settings::load_from(&d.join("s.json")), s); }
#[test] fn partial_json_uses_defaults() { write(p, r#"{"silent":true,"unknown_field":1}"#); let s = Settings::load_from(p); assert!(s.silent); assert_eq!(s.jpeg_quality, 90); assert_eq!(s.hotkeys.region, "PrtScr"); }
#[test] fn broken_json_keeps_backup() { write(p, "{not json"); let s = Settings::load_from(p); assert_eq!(s, Settings::default()); assert!(p.with_extension("json.bak").exists()); }
#[test] fn jpeg_quality_clamped() { write(p, r#"{"jpeg_quality":10}"#); assert_eq!(Settings::load_from(p).jpeg_quality, 50); }
#[test] fn remembered_area_clamped() { let a = Area{monitor:"X".into(),x:1800,y:1000,w:400,h:300}; let c = a.clamp_to(1920,1080).unwrap(); assert!(c.x as u32 + c.w <= 1920 && c.y as u32 + c.h <= 1080); assert!(Area{monitor:"X".into(),x:5000,y:0,w:10,h:10}.clamp_to(1920,1080).is_none()); }
```
- [ ] **Step 2:** `cargo test settings` → FAIL (не определено).
- [ ] **Step 3:** Реализовать. Битый JSON переименовывается в `settings.json.bak`, затем берутся значения по умолчанию.
- [ ] **Step 4:** `cargo test settings` → PASS.
- [ ] **Step 5:** Commit `feat: settings model and persistence`.

---

### Task 3: Шаблон имени файла

**Files:**
- Create: `src/filename.rs` (+ `tests`)

**Interfaces:**
- Produces:
```rust
pub struct NameCtx<'a> { pub now: chrono::NaiveDateTime, pub counter: u32, pub window_title: &'a str }
pub fn render(template: &str, ctx: &NameCtx) -> String;              // без расширения
pub fn unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf;    // "x.png", затем "x (2).png", ...
pub fn invalid_chars(template: &str) -> Vec<char>;                   // для подсветки в UI
pub const PRESETS: &[(&str, &str)];                                  // (подпись, шаблон)
```
Токены: `{YYYY} {MM} {DD} {hh} {mm} {ss} {n}` (4 знака с нулями) `{w}`. Пресеты: `"Скриншот {YYYY}-{MM}-{DD} {hh}-{mm}-{ss}"`, `"Скриншот {DD}.{MM}.{YYYY} {hh}-{mm}"`, `"Скриншот {n}"`, `"{w} — {YYYY}-{MM}-{DD} {hh}-{mm}"`.

- [ ] **Step 1: Тесты**
```rust
#[test] fn renders_tokens() { assert_eq!(render("S-{YYYY}{MM}{DD}-{hh}{mm}{ss}-{n}", &ctx(2026,12,4,23,51,33, 7, "")), "S-20261204-235133-0007"); }
#[test] fn sanitizes_window_title() { assert_eq!(render("{w}", &ctx_w(r#"a:b/c*?"#)), "a_b_c__"); }
#[test] fn empty_falls_back() { assert_eq!(render("{w}", &ctx_w("")), "Скриншот"); assert_eq!(render("   ", &ctx_w("x")), "Скриншот"); }
#[test] fn no_overwrite() { let d = tempdir(); touch(d.join("a.png")); assert_eq!(unique_path(&d, "a", "png"), d.join("a (2).png")); }
#[test] fn flags_invalid() { assert_eq!(invalid_chars("a<b>|"), vec!['<','>','|']); }
```
- [ ] **Step 2:** Запустить → FAIL. **Step 3:** Реализовать (заголовок окна обрезать до 80 символов). **Step 4:** → PASS. **Step 5:** Commit `feat: filename templates`.

---

### Task 4: Захват экрана

**Files:**
- Create: `src/capture.rs` (+ `tests`)

**Interfaces:**
- Produces:
```rust
pub struct MonitorInfo { pub device: String, pub rect: RECT /* виртуальный рабочий стол, физ. пиксели */, pub scale: f32 }
pub struct Shot { pub image: image::RgbaImage, pub origin: (i32, i32) /* левый-верхний угол в вирт. координатах */ }
pub fn monitors() -> Vec<MonitorInfo>;
pub fn monitor_under_cursor() -> MonitorInfo;
pub fn grab_monitor(m: &MonitorInfo, with_cursor: bool) -> anyhow::Result<Shot>;
pub fn grab_all(with_cursor: bool) -> anyhow::Result<Shot>;          // склейка по rect, пустоты прозрачные
pub fn foreground_window_rect() -> Option<(RECT, String /* title */)>; // DwmGetWindowAttribute(DWMWA_EXTENDED_FRAME_BOUNDS), без тени
pub fn window_rects_at_z() -> Vec<(RECT, String)>;                    // видимые окна сверху вниз, для подсветки окна под курсором в оверлее
pub fn virtual_to_monitor_px(p: (i32, i32), m: &MonitorInfo) -> (u32, u32);
pub fn stitch_layout(rects: &[RECT]) -> (RECT /* bbox */, Vec<(u32, u32)> /* offset каждого */);
```
DXGI Desktop Duplication через `windows_capture::dxgi_duplication_api`. Пустой первый кадр (`LastPresentTime == 0`) — повторить до 5 раз с таймаутом 33 мс. Курсор рисовать самим, если `with_cursor` (`GetCursorInfo` + `DrawIconEx` в DIB с последующим наложением), т.к. DXGI его не включает.

- [ ] **Step 1: Тесты** (чистые функции геометрии)
```rust
#[test] fn stitch_two_side_by_side() { let (b, off) = stitch_layout(&[r(0,0,1920,1080), r(1920,0,4480,1440)]); assert_eq!(b, r(0,0,4480,1440)); assert_eq!(off, vec![(0,0),(1920,0)]); }
#[test] fn stitch_negative_left() { let (b, off) = stitch_layout(&[r(-2560,0,0,1440), r(0,0,1920,1080)]); assert_eq!(b.left, -2560); assert_eq!(off[1], (2560,0)); }
#[test] fn virtual_to_monitor_px_scaled() { let m = MonitorInfo{device:"B".into(), rect:r(1920,0,4800,1620), scale:1.5}; assert_eq!(virtual_to_monitor_px((1920+300,150), &m), (300,150)); }
```
- [ ] **Step 2:** → FAIL. **Step 3:** Реализовать. **Step 4:** → PASS.
- [ ] **Step 5: Ручная проверка:** временный пункт трея «Тест захвата» кладёт `grab_monitor(monitor_under_cursor())` в `%TEMP%\rs-test.png`. На обоих мониторах картинка правильного размера, курсор на месте. Пункт удалить.
- [ ] **Step 6:** Commit `feat: screen capture (dxgi), monitor geometry`.

---

### Task 5: Глобальные хоткеи и мышь

**Files:**
- Create: `src/hotkeys.rs` (+ `tests`)

**Interfaces:**
- Produces:
```rust
pub struct Combo { pub mods: u32 /* MOD_ALT|MOD_CONTROL|MOD_SHIFT|MOD_WIN */, pub vk: u32 }
pub fn parse(s: &str) -> Option<Combo>;           // "Ctrl+Shift+PrtScr"
pub fn format(c: &Combo) -> String;               // обратно, порядок Ctrl+Alt+Shift+Win+Key
pub fn from_key_event(mods: u32, vk: u32) -> Option<Combo>; // для поля записи хоткея; одиночный модификатор → None
pub enum Action { Region, Window, Monitor, Desktop, Record, Pause, Draw }
pub fn register_all(h: &Hotkeys) -> Vec<(Action, Result<(), String>)>; // ошибки → подсветка полей
pub fn unregister_all();
pub fn set_mouse_both(screenshot: bool, video: bool); // WH_MOUSE_LL; ЛКМ+ПКМ одновременно (окно 150 мс), для video — при зажатых Ctrl+Shift; клики глотаются
// события приходят в UI-поток через slint::invoke_from_event_loop(move || on_action(a))
pub fn start(on_action: impl Fn(Action) + Send + 'static);
```
Имена клавиш: `PrtScr`=VK_SNAPSHOT, `Pause`=VK_PAUSE, буквы/цифры, `F1`…`F24`. Окно сообщений для `WM_HOTKEY` — отдельный поток со своим message loop.

- [ ] **Step 1: Тесты**
```rust
#[test] fn parse_roundtrip() { for s in ["PrtScr","Alt+PrtScr","Ctrl+Shift+PrtScr","Shift+Pause","Ctrl+Shift+D","Win+F12"] { assert_eq!(format(&parse(s).unwrap()), s); } }
#[test] fn parse_rejects() { assert!(parse("").is_none()); assert!(parse("Ctrl+").is_none()); assert!(parse("Ctrl+Банан").is_none()); }
#[test] fn modifier_only_is_none() { assert!(from_key_event(MOD_CONTROL, VK_CONTROL as u32).is_none()); }
#[test] fn register_conflict_reports() { let c = parse("Ctrl+Alt+F23").unwrap(); let _hold = raw_register(c); let r = register_all(&hk_with_region("Ctrl+Alt+F23")); assert!(r.iter().any(|(a, e)| matches!(a, Action::Region) && e.is_err())); }
```
- [ ] **Step 2:** → FAIL. **Step 3:** Реализовать. **Step 4:** → PASS.
- [ ] **Step 5:** Commit `feat: global hotkeys and mouse chord`.

---

### Task 6: Оверлей выделения

**Files:**
- Create: `src/overlay.rs`, `ui/overlay.slint`

**Interfaces:**
- Consumes: `capture::{monitor_under_cursor, grab_monitor, grab_all, window_rects_at_z, MonitorInfo, Shot}`, `Settings::{remember_area, last_area}`.
- Produces:
```rust
pub enum Mode { Region, Monitor, Desktop, Window }
pub enum Outcome { Selected { shot: Shot, rect: (u32,u32,u32,u32) /* в пикселях shot */, title: String }, Cancelled }
pub fn open(mode: Mode, settings: &Settings, done: impl FnOnce(Outcome) + 'static);
```

Поведение (из спеки):
- `Region`: одно окно Slint без рамок, поверх всех, ровно на `rect` монитора под курсором. Фон — замороженный кадр, затемнение 50% вне выделения. Остальные мониторы не трогать.
- Окно под курсором подсвечивается рамкой. Клик без протягивания (< 4 px) выбирает это окно.
- Лупа 8× 15×15 px рядом с курсором + координаты + `#RRGGBB` пикселя. Прячется после отпускания кнопки.
- ПКМ → контекстное меню: «Весь этот экран», «Все экраны», «Активное окно», «Отмена». «Все экраны» закрывает текущее окно и открывает `Desktop`.
- `Desktop`: одно окно на bbox всех мониторов поверх `grab_all`.
- `Monitor`/`Window`: без выделения, сразу `Outcome::Selected` на весь монитор / прямоугольник активного окна.
- Esc → `Cancelled`. Если `remember_area` и есть `last_area` на том же мониторе — стартовать с неё (после `clamp_to`).
- После выделения не закрывать окно: оно же становится холстом редактора (Task 8).

- [ ] **Step 1:** Реализовать.
- [ ] **Step 2: Ручная проверка на двух мониторах (100% и 150%):** PrtScr на мониторе A — затемнён только A, видео на B продолжает играть. Рамка совпадает с итоговым скрином до пикселя (сравнить с `rs-test.png`). ПКМ → «Все экраны» — затемнены оба. Клик по окну выделяет окно без тени. Esc закрывает.
- [ ] **Step 3:** Commit `feat: per-monitor selection overlay`.

---

### Task 7: Модель пометок и растеризатор

**Files:**
- Create: `src/editor/mod.rs`, `src/editor/model.rs`, `src/editor/render.rs` (+ `tests` в обоих)

**Interfaces:**
- Produces:
```rust
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub enum Tool { Arrow, Line, Pen, Marker, Rect, Ellipse, Text, Number, Blur }
pub enum Shape {
    Arrow { a: Pt, b: Pt, w: f32, color: u32 },
    Line { a: Pt, b: Pt, w: f32, color: u32 },
    Pen { pts: Vec<Pt>, w: f32, color: u32 },
    Marker { pts: Vec<Pt>, w: f32, color: u32 },   // полупрозрачный (alpha 0x66), толщина ×4, плоские концы
    Rect { a: Pt, b: Pt, w: f32, color: u32 },
    Ellipse { a: Pt, b: Pt, w: f32, color: u32 },
    Text { at: Pt, text: String, size: f32, color: u32 },
    Number { at: Pt, n: u32, r: f32, color: u32 }, // залитый круг, белая цифра
    Blur { a: Pt, b: Pt },
}
pub struct Doc { pub base: image::RgbaImage, pub shapes: Vec<Shape> }
impl Doc {
    pub fn push(&mut self, s: Shape);
    pub fn undo(&mut self) -> bool;
    pub fn next_number(&self) -> u32;                 // max(n)+1, после undo пересчитывается
    pub fn render(&self) -> image::RgbaImage;         // base + все фигуры
}
pub fn size_for(tool: Tool, thickness: u8) -> f32;    // Text: 10 + 2*t px; Number: радиус 8 + 2*t; остальные: t
```
Растеризация — `tiny-skia` (сглаживание вкл.). Текст — `ab_glyph` со шрифтом `C:\Windows\Fonts\segoeui.ttf`, запасной — `arial.ttf`. Наконечник стрелки — залитый треугольник длиной `max(10, 3w)`. Размытие — пикселизация блоками `max(10, min(w,h)/12)` px; блок заливается средним цветом, чтобы текст под ним гарантированно не читался.

- [ ] **Step 1: Тесты**
```rust
#[test] fn numbers_increment_and_undo() { let mut d = doc(100,100); d.push(num(d.next_number())); d.push(num(d.next_number())); assert_eq!(d.next_number(), 3); d.undo(); assert_eq!(d.next_number(), 2); }
#[test] fn undo_empty_is_false() { assert!(!doc(10,10).undo()); }
#[test] fn render_keeps_size() { let d = doc(123,45); assert_eq!(d.render().dimensions(), (123,45)); }
#[test] fn rect_draws_color() { let mut d = doc(50,50); d.push(Shape::Rect{a:pt(10,10),b:pt(40,40),w:4.0,color:0xFF0000}); let p = d.render().get_pixel(10,25).0; assert!(p[0] > 200 && p[1] < 60); }
#[test] fn blur_destroys_detail() { let mut d = doc_checker(64,64); d.push(Shape::Blur{a:pt(0,0),b:pt(64,64)}); let img = d.render(); let block = img.get_pixel(0,0); assert_eq!(img.get_pixel(1,0), block); }
#[test] fn base_untouched() { let mut d = doc(20,20); let before = d.base.clone(); d.push(line()); d.render(); assert_eq!(d.base, before); }
```
- [ ] **Step 2:** → FAIL. **Step 3:** Реализовать. **Step 4:** → PASS.
- [ ] **Step 5:** Commit `feat: annotation model and rasterizer`.

---

### Task 8: Редактор (UI и действия)

**Files:**
- Create: `ui/editor.slint`, `src/editor/ui.rs`, `src/output.rs` (+ `tests`), `src/actions.rs`
- Modify: `ui/overlay.slint` (встроить панели), `src/overlay.rs`

**Interfaces:**
- Consumes: `overlay::Outcome`, `editor::{Doc, Shape, Tool, size_for}`, `Settings`, `filename::{render, unique_path}`.
- Produces:
```rust
// output.rs
pub fn encode(img: &RgbaImage, fmt: ImageFormat, jpeg_quality: u8) -> anyhow::Result<Vec<u8>>; // JPEG: альфу на белый фон
pub fn to_clipboard(img: &RgbaImage) -> anyhow::Result<()>;                                   // arboard
pub fn save_auto(img: &RgbaImage, s: &Settings, title: &str) -> anyhow::Result<PathBuf>;       // shots_dir + шаблон, create_dir_all
pub fn deliver(img: &RgbaImage, s: &Settings, title: &str) -> anyhow::Result<Option<PathBuf>>; // буфер всегда + файл если also_save_file
// actions.rs
pub fn save_as_dialog(img: &RgbaImage, s: &Settings, title: &str) -> anyhow::Result<Option<PathBuf>>; // rfd, фильтры PNG/JPEG/WebP, старт в shots_dir
pub fn print(img: &RgbaImage) -> anyhow::Result<()>;   // PNG во %TEMP%, ShellExecuteW verb "print"
pub fn ocr(img: &RgbaImage) -> anyhow::Result<String>; // Windows.Media.Ocr, язык из профиля пользователя (ru+en)
pub fn pin(img: RgbaImage);                            // окно без рамки, поверх всех, таскается, колесо — масштаб, Esc/двойной клик — закрыть
```

Поведение (из спеки):
- Верхняя панель у рамки: стрелка, линия, карандаш, маркер, прямоугольник, овал, текст, номер, размытие | ползунок толщины 1–20 | цвет (8 готовых + «Другой…») | отмена. Иконки Lucide (SVG в `ui/icons/`, лицензию ISC положить в `THIRD_PARTY.md`).
- Боковая панель: OCR, закрепить, печать, копировать, сохранить как, закрыть.
- Активный инструмент при открытии — `settings.last_tool`; толщина и цвет из настроек, при смене сохраняются.
- Пока пометок нет, рамку можно двигать и тянуть за 8 маркеров. После первой пометки рамка фиксируется.
- Клавиши: Enter = `deliver` + закрыть; Ctrl+C = в буфер + закрыть; Ctrl+S = сохранить как; Ctrl+Z = отмена; Esc = закрыть без сохранения.
- Превью = `Doc::render()` кропа, перерисовывать на каждое изменение (кроп обычно мал; если медленно на 4K — кешировать слой без последней фигуры).
- `always_editor == false`: сразу после выделения `deliver` и закрыть.
- OCR: результат в буфер + тост «Текст скопирован». Пустой результат — тост «Текст не найден».
- Ошибка сохранения (нет прав, диск полон) — тост с текстом ошибки, редактор не закрывается, данные не теряются.

- [ ] **Step 1: Тесты `output`**
```rust
#[test] fn png_roundtrip() { let img = sample(); let b = encode(&img, ImageFormat::Png, 90).unwrap(); assert_eq!(image::load_from_memory(&b).unwrap().to_rgba8(), img); }
#[test] fn jpeg_quality_affects_size() { let img = noise(256,256); assert!(encode(&img, ImageFormat::Jpeg, 50).unwrap().len() < encode(&img, ImageFormat::Jpeg, 100).unwrap().len()); }
#[test] fn webp_lossless_roundtrip() { let img = sample(); let b = encode(&img, ImageFormat::Webp, 90).unwrap(); assert_eq!(image::load_from_memory(&b).unwrap().to_rgba8(), img); }
#[test] fn save_auto_creates_dir() { let d = tempdir(); let s = Settings{ shots_dir: d.join("a/b"), ..Default::default() }; let p = save_auto(&sample(), &s, "t").unwrap(); assert!(p.exists() && p.starts_with(d.join("a/b"))); }
```
- [ ] **Step 2:** → FAIL. **Step 3:** Реализовать `output.rs`. **Step 4:** → PASS.
- [ ] **Step 5:** Реализовать UI редактора и `actions.rs`.
- [ ] **Step 6: Ручная проверка:** каждый инструмент рисует, ползунок меняет толщину у всех, номера идут 1-2-3 и после отмены продолжаются правильно, размытие делает текст нечитаемым, Ctrl+V в Telegram вставляет картинку с пометками, «Сохранить как» пишет PNG/JPEG/WebP, печать открывает системный диалог, OCR копирует русский текст, закреплённое окно висит поверх.
- [ ] **Step 7:** Commit `feat: editor toolbar, output, print, ocr, pin`.

---

### Task 9: Тихий режим и поток «хоткей → результат»

**Files:**
- Create: `src/flow.rs`
- Modify: `src/main.rs`

**Interfaces:**
- Consumes: `hotkeys::{start, Action}`, `overlay::open`, `capture::*`, `output::deliver`, `tray::toast`.
- Produces: `pub fn on_action(a: Action, s: &Settings)`; `pub fn foreground_is_fullscreen(m: &MonitorInfo) -> bool` (окно переднего плана покрывает весь `rect` монитора и это не рабочий стол/оболочка).

Поведение:
- `silent || (silent_auto_fullscreen && foreground_is_fullscreen(монитор под курсором))`: `grab_monitor` → `deliver` без единого окна и без тостов. `Action::Desktop` в этом режиме → `grab_all`.
- Иначе `Region/Monitor/Desktop/Window` → `overlay::open` с соответствующим `Mode`.
- `Record/Pause/Draw` → тост «Будет в следующей версии» (План 2).
- Повторный PrtScr, пока открыт оверлей, игнорируется.
- После `Outcome::Selected` в режиме `Region`: если `remember_area`, записать `last_area` (device монитора + rect) и сохранить настройки.
- На старте `main`: если `autostart`, вызвать `set_autostart(true)`, чтобы путь в `Run` указывал на текущий exe (exe могли переместить).

- [ ] **Step 1:** Реализовать.
- [ ] **Step 2: Ручная проверка:** игра в полноэкранном режиме + PrtScr → игра не свернулась, картинка в буфере и (если включено) в файле. Тихий режим из трея работает так же на рабочем столе.
- [ ] **Step 3:** Commit `feat: silent mode and hotkey flow`.

---

### Task 10: Окно настроек (Общие, Горячие клавиши, Скриншоты) и панель выбора

**Files:**
- Modify: `ui/app.slint`, `src/main.rs`
- Create: `ui/settings_general.slint`, `ui/settings_hotkeys.slint`, `ui/settings_shots.slint`, `ui/name_dialog.slint`, `ui/pick_panel.slint`

**Interfaces:**
- Consumes: `Settings`, `winsys::*`, `hotkeys::{register_all, from_key_event, format}`, `filename::{render, invalid_chars, PRESETS}`.

Поведение (из спеки и скринов оригинала; вид — как NetRusty, светлая тема как на скринах):
- Слева меню: Общие, Горячие клавиши, Скриншоты, Видео, О программе. «Видео» и «О программе» в этом плане — заглушка «Будет в следующей версии». Блока «Место в облаке» и «ПРО» нет; внизу слева — логотип и версия.
- **Общие:** «Тихий режим» (с подсказкой «?»: полноэкранные игры не сворачиваются, без оверлея и уведомлений) + вложенная «Включать автоматически в полноэкранных приложениях»; «Запускать при старте Windows» (сразу `set_autostart`); «Проверять наличие обновлений»; «Действие по клику в трее» (Показать панель выбора / Скриншот области / Запись видео).
- **Горячие клавиши:** 7 полей из Global Constraints. Клик по полю → «Нажмите сочетание…», запись через `from_key_event`, крестик очищает. Конфликт → красная рамка + подсказка «Занято другой программой». Две галочки про мышь. Сверху, если `snipping_prtscr_enabled()`: жёлтая плашка «PrtScr сейчас забирает Windows (Ножницы)» + кнопка «Отключить» → `disable_snipping_prtscr()` + «Может понадобиться выйти из системы». Та же плашка один раз при первом запуске.
- **Скриншоты → Куда сохранять:** карточка из двух строк: «📋 Буфер обмена — всегда» и «💾 Также сохранять на компьютер» (галочка). Под ней поле «Папка» (клик по полю и кнопка «Обзор…» → `rfd::FileDialog::pick_folder`) и поле «Имя файла» (клик → `name_dialog`). Если галочка выключена, поля скрыты, а не серые.
- **name_dialog:** выпадающий список `PRESETS` с готовым предпросмотром каждого; поле шаблона; кнопки «+ Дата», «+ Время», «+ Номер», «+ Название окна» вставляют `{YYYY}-{MM}-{DD}`, `{hh}-{mm}-{ss}`, `{n}`, `{w}` в позицию курсора; живой предпросмотр `render(...) + ".png"`; недопустимые символы подсвечены, кнопка «Сохранить» неактивна, пока они есть.
- **Формат:** PNG / JPEG / WebP. При JPEG появляется ползунок «Качество» 50–100 с числом. Подсказка под списком: «PNG — без потерь, чёткий текст. JPEG — меньше файл, мылит текст. WebP — без потерь и меньше PNG, но старые программы его не открывают».
- **Редактор:** «Всегда активировать редактор», «Запоминать выделенную область».
- **Прочее:** «Показывать курсор мыши».
- Все изменения применяются и сохраняются сразу (без кнопки «Сохранить»). Изменение хоткея → `unregister_all` + `register_all`.
- **pick_panel** (ЛКМ по трею при `ShowPanel`): маленькое окно у трея с тремя кнопками «Скриншот», «Видео», «Все экраны»; закрывается при потере фокуса.

- [ ] **Step 1:** Реализовать вкладки и диалог.
- [ ] **Step 2: Ручная проверка (exe из Проводника):** каждая галочка переживает перезапуск; автозапуск появляется/исчезает в `HKCU\...\Run`; смена хоткея на `Ctrl+Alt+S` работает сразу; плашка PrtScr отключает перехват Windows; диалог имени не даёт сохранить `a:b`; JPEG-ползунок влияет на размер файла.
- [ ] **Step 3:** Commit `feat: settings window and tray pick panel`.

---

### Task 11: README и первая сборка

**Files:**
- Create: `README.md`, `LICENSE` (MIT, Ubronies), `THIRD_PARTY.md`

- [ ] **Step 1:** README: что это, скриншот, установка (скачать exe из Releases), горячие клавиши, сборка из исходников. Без облака и аккаунтов.
- [ ] **Step 2:** `cargo test` → все PASS; `cargo build --release` → exe; размер exe записать в README (цель спеки — 10–20 МБ для полной версии).
- [ ] **Step 3:** Commit `docs: readme, license`.
