fn main() {
    slint_build::compile("ui/app.slint").unwrap();
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // id 1 — иконка exe и окна; 2/3 — значок трея под тёмную/светлую панель задач
        winresource::WindowsResource::new()
            .set_icon("ui/assets/icon.ico")
            .set_icon_with_id("ui/assets/tray-dark.ico", "2")
            .set_icon_with_id("ui/assets/tray-light.ico", "3")
            .set_manifest_file("app.manifest")
            .compile()
            .unwrap();
    }
}
