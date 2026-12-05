//! Проверка обновлений: на старте (если включено), из трея и кнопкой в «О программе».
//! Сеть — в фоновом потоке; вопрос «обновить?» — системным окном, итог — в «О программе» или уведомлением.
use rustshooter::update;
use std::cell::Cell;

thread_local! { static BUSY: Cell<bool> = const { Cell::new(false) }; }

const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// Сообщить итог: строкой в «О программе»; если окно настроек закрыто и проверку просили руками — уведомлением.
fn report(text: &str, manual: bool) {
    let visible = crate::settings_ui::set_update_status(text, BUSY.with(Cell::get));
    if manual && !visible { crate::tray::toast("RustShooter", text); }
}

fn ask(text: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (t, c) = (w(text), w("RustShooter"));
    // SAFETY: строки с NUL, окна-владельца нет
    unsafe { MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), MB_YESNO | MB_ICONQUESTION | MB_TOPMOST | MB_SETFOREGROUND) == IDYES }
}

/// `manual` — нажали кнопку: отвечаем и «у вас последняя версия», и ошибкой сети.
pub fn check(manual: bool) {
    if BUSY.with(|b| b.replace(true)) { return; }
    if manual { report("Проверяю обновления…", manual); }
    std::thread::spawn(move || {
        let r = update::latest();
        let _ = slint::invoke_from_event_loop(move || done(r, manual));
    });
}

fn done(r: Result<Option<update::Release>, String>, manual: bool) {
    BUSY.with(|b| b.set(false));
    let rel = match r {
        Ok(Some(rel)) if update::is_newer(&rel.version, CURRENT) => rel,
        Ok(_) => return report(&format!("У вас последняя версия ({CURRENT})"), manual),
        Err(e) => return report(&format!("Не удалось проверить обновления: {e}"), manual),
    };
    let Some(url) = rel.exe_url else {
        return report(&format!("Доступна версия {}, но в релизе нет exe — скачайте со страницы GitHub", rel.version), true);
    };
    report(&format!("Доступна версия {}", rel.version), false);
    let Ok(exe) = std::env::current_exe() else { return };
    BUSY.with(|b| b.set(true));
    // вопрос и загрузка — в фоне: окно MessageBox не должно держать цикл событий программы
    std::thread::spawn(move || {
        let r = if ask(&format!("Доступна версия {} (у вас {CURRENT}). Обновить сейчас?", rel.version)) {
            let _ = slint::invoke_from_event_loop(|| { crate::settings_ui::set_update_status("Скачиваю обновление…", true); });
            update::https_get(&url).and_then(|b| update::swap_in(&exe, &b)).map(|()| Some(exe))
        } else { Ok(None) };
        let _ = slint::invoke_from_event_loop(move || {
            BUSY.with(|b| b.set(false));
            match r {
                Ok(Some(exe)) => {
                    // новая копия стартует, эта уходит; мьютекс отпускаем заранее, иначе новая решит, что она вторая
                    crate::tray::release();
                    match crate::install::launch(&exe) {
                        Ok(()) => { let _ = slint::quit_event_loop(); }
                        Err(e) => report(&format!("Обновилось, но не запустилось: {e}. Запустите RustShooter заново."), true),
                    }
                }
                Ok(None) => { crate::settings_ui::set_update_status("", false); }
                Err(e) => report(&format!("Не обновилось: {e}"), true),
            }
        });
    });
}
