#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

slint::include_modules!();

mod tray;
mod overlay;
mod install;
mod actions;
mod editor_ui;
mod flow;
use slint::ComponentHandle;
use tray::TrayCmd;
use rustshooter::hotkeys::Action;
use rustshooter::settings::TrayClick;

fn main() {
    if std::env::args().any(|a| a == install::UNINSTALL_ARG) { return install::uninstall(); }
    if !tray::single() { return; }
    if install::is_installed() {
        // версия в «Приложениях» и путь автозапуска — к этой копии
        install::register_uninstall();
        let _ = rustshooter::winsys::set_autostart(rustshooter::settings::Settings::load().autostart);
    }
    // рисуем видеокартой (кадр 4K перерисовывается на каждое движение мыши); нет OpenGL — программно
    let sel = || slint::BackendSelector::new().with_winit_window_attributes_hook(overlay::window_attributes);
    if sel().renderer_name("femtovg".into()).select().is_err() { let _ = sel().renderer_name("software".into()).select(); }
    rustshooter::capture::warm_up();
    overlay::prewarm();
    tray::set_can_install(!install::is_installed() && !install::is_dev_build());
    let settings = SettingsWindow::new().expect("окно настроек");
    let weak = settings.as_weak();
    let cur = flow::settings();
    tray::set_silent(cur.silent);
    // хоткеи приходят из своего потока — в цикл событий UI
    rustshooter::hotkeys::start(|a| { let _ = slint::invoke_from_event_loop(move || flow::on_action(a)); });
    apply_hotkeys(&cur);
    tray::install(move |cmd| { match cmd {
        TrayCmd::Settings | TrayCmd::About => { if let Some(w) = weak.upgrade() { let _ = w.show(); } }
        TrayCmd::Screenshot => flow::on_action(Action::Region),
        TrayCmd::Click => match flow::settings().tray_click {
            TrayClick::ShowPanel | TrayClick::Region => flow::on_action(Action::Region),
            TrayClick::Video => tray::toast("RustShooter", "Запись видео будет в следующей версии"),
        },
        TrayCmd::ToggleSilent => {
            flow::update(|s| s.silent = !s.silent);
            tray::set_silent(flow::settings().silent);
        }
        TrayCmd::Install => match install::install().and_then(|exe| { tray::release(); install::launch(&exe) }) {
            Ok(()) => { let _ = slint::quit_event_loop(); }
            Err(e) => tray::toast("RustShooter", &format!("Не установилось: {e}")),
        },
        TrayCmd::Quit => { let _ = slint::quit_event_loop(); }
        _ => tray::toast("RustShooter", "Будет в следующей версии"),
    }});
    // окон может не быть вовсе: программа живёт в трее
    slint::run_event_loop_until_quit().expect("цикл событий");
    tray::remove();
}

/// Зарегистрировать хоткеи и «две кнопки мыши».
fn apply_hotkeys(s: &rustshooter::settings::Settings) -> Vec<(Action, Result<(), String>)> {
    let r = rustshooter::hotkeys::register_all(&s.hotkeys);
    rustshooter::hotkeys::set_mouse_both(s.mouse_both_screenshot, s.mouse_both_video);
    r
}
