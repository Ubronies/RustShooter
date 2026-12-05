#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

slint::include_modules!();

mod tray;
mod overlay;
mod install;
mod actions;
mod editor_ui;
mod flow;
mod settings_ui;
mod record_ui;
mod layered;
mod draw_layer;
mod highlight_ui;
mod camera_ui;
#[cfg(test)]
mod test_ui;
use tray::TrayCmd;
use rustshooter::hotkeys::Action;
use rustshooter::settings::TrayClick;

fn main() {
    if std::env::args().any(|a| a == install::UNINSTALL_ARG) { return install::uninstall(); }
    if !tray::single() { return; }
    // первый запуск: файла настроек ещё нет
    let first_run = !rustshooter::settings::Settings::path().exists();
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
    // хоткеи приходят из своего потока — в цикл событий UI; регистрирует их setup ниже
    rustshooter::hotkeys::start(|a| { let _ = slint::invoke_from_event_loop(move || flow::on_action(a)); });
    let show_settings = settings_ui::setup(&settings);
    if first_run && rustshooter::winsys::snipping_prtscr_enabled() {
        // PrtScr забирают «Ножницы» — сразу показать плашку на вкладке горячих клавиш
        settings.set_page(1);
        show_settings();
        flow::update(|_| {});
    } else if std::env::args().any(|a| a == "--settings") {
        show_settings();
    }
    let cur = flow::settings();
    tray::set_silent(cur.silent);
    tray::install(move |cmd| { match cmd {
        TrayCmd::Settings | TrayCmd::About => show_settings(),
        TrayCmd::Screenshot => flow::on_action(Action::Region),
        TrayCmd::Video => flow::on_action(Action::Record),
        TrayCmd::Click => match flow::settings().tray_click {
            TrayClick::ShowPanel => settings_ui::show_pick_panel(),
            TrayClick::Region => flow::on_action(Action::Region),
            TrayClick::Video => flow::on_action(Action::Record),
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
