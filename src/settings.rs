//! Настройки: %APPDATA%\RustShooter\settings.json. Недостающие поля — по умолчанию, битый файл уходит в .bak.
use crate::editor::Tool;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TrayClick { #[default] ShowPanel, Region, Video }

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ImageFormat { #[default] Png, Jpeg, Webp }

/// Пресет качества видео: максимум размера, fps и битрейт — в `record::preset`.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum VideoQuality { Hd720, #[default] FullHd30, FullHd60, Qhd60, Uhd60 }

/// Размер круглого окна камеры.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CamSize { S, #[default] M, L }

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
#[serde(default)]
pub struct Hotkeys {
    pub region: String,
    pub window: String,
    pub monitor: String,
    pub desktop: String,
    pub record: String,
    pub pause: String,
    pub draw: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        let s = |v: &str| v.to_string();
        Hotkeys {
            region: s("PrtScr"),
            window: s("Alt+PrtScr"),
            monitor: s("Shift+PrtScr"),
            desktop: s("Ctrl+PrtScr"),
            record: s("Ctrl+Shift+PrtScr"),
            pause: s("Shift+Pause"),
            draw: s("Ctrl+Shift+D"),
        }
    }
}

/// Запомненная рамка: координаты в пикселях монитора `monitor` (device name).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Area { pub monitor: String, pub x: i32, pub y: i32, pub w: u32, pub h: u32 }

impl Area {
    /// Подогнать под монитор; None — рамка целиком за его пределами (монитор сменился).
    pub fn clamp_to(&self, mon_w: u32, mon_h: u32) -> Option<Area> {
        let (mw, mh) = (mon_w as i64, mon_h as i64);
        let (x0, y0) = ((self.x as i64).max(0), (self.y as i64).max(0));
        let (x1, y1) = ((self.x as i64 + self.w as i64).min(mw), (self.y as i64 + self.h as i64).min(mh));
        if x1 - x0 < 2 || y1 - y0 < 2 { return None; }
        Some(Area { monitor: self.monitor.clone(), x: x0 as i32, y: y0 as i32, w: (x1 - x0) as u32, h: (y1 - y0) as u32 })
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Settings {
    pub silent: bool,
    pub silent_auto_fullscreen: bool,
    pub autostart: bool,
    pub check_updates: bool,
    pub tray_click: TrayClick,
    pub hotkeys: Hotkeys,
    pub mouse_both_screenshot: bool,
    pub mouse_both_video: bool,
    pub also_save_file: bool,
    pub shots_dir: PathBuf,
    pub shot_name: String,
    pub format: ImageFormat,
    pub jpeg_quality: u8,
    pub always_editor: bool,
    pub remember_area: bool,
    pub last_area: Option<Area>,
    pub last_tool: Tool,
    pub thickness: u8,
    pub color: u32,
    pub show_cursor: bool,
    pub video_dir: PathBuf,
    pub video_name: String,
    pub video_quality: VideoQuality,
    /// false — после выделения показывается кнопка «Старт»
    pub record_immediately: bool,
    /// id устройства; Some("") — по умолчанию, None — выключено
    pub mic: Option<String>,
    /// устройство вывода для loopback; та же схема, что у `mic`
    pub system_audio: Option<String>,
    /// symbolic link камеры; None — не подключена
    pub camera: Option<String>,
    pub cam_size: CamSize,
    pub highlight_cursor: bool,
    pub highlight_clicks: bool,
    pub mute_warning: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            silent: false,
            silent_auto_fullscreen: true,
            autostart: true,
            check_updates: true,
            tray_click: TrayClick::ShowPanel,
            hotkeys: Hotkeys::default(),
            mouse_both_screenshot: false,
            mouse_both_video: false,
            also_save_file: false,
            shots_dir: crate::winsys::known_folder_pictures().join("RustShooter"),
            shot_name: "Скриншот {YYYY}-{MM}-{DD} {hh}-{mm}-{ss}".into(),
            format: ImageFormat::Png,
            jpeg_quality: 90,
            always_editor: true,
            remember_area: false,
            last_area: None,
            last_tool: Tool::Arrow,
            thickness: 4,
            color: 0xE5483B,
            show_cursor: true,
            video_dir: crate::winsys::known_folder_videos().join("RustShooter"),
            video_name: "Видео {YYYY}-{MM}-{DD} {hh}-{mm}-{ss}".into(),
            video_quality: VideoQuality::FullHd30,
            record_immediately: true,
            mic: Some(String::new()),
            system_audio: None,
            camera: None,
            cam_size: CamSize::M,
            highlight_cursor: false,
            highlight_clicks: false,
            mute_warning: true,
        }
    }
}

impl Settings {
    pub fn path() -> PathBuf {
        PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("RustShooter").join("settings.json")
    }

    pub fn load() -> Settings { Self::load_from(&Self::path()) }
    pub fn save(&self) -> io::Result<()> { self.save_to(&Self::path()) }

    pub fn load_from(p: &Path) -> Settings {
        let Ok(text) = std::fs::read_to_string(p) else { return Settings::default() };
        match serde_json::from_str::<Settings>(&text) {
            Ok(s) => s.clamped(),
            Err(_) => {
                // битый файл не затираем молча: он остаётся рядом для разбора
                let _ = std::fs::rename(p, p.with_extension("json.bak"));
                Settings::default()
            }
        }
    }

    /// Через временный файл: выключение посреди записи не оставит полупустой JSON.
    pub fn save_to(&self, p: &Path) -> io::Result<()> {
        if let Some(dir) = p.parent() { std::fs::create_dir_all(dir)?; }
        let tmp = p.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).map_err(io::Error::other)?)?;
        std::fs::rename(&tmp, p)
    }

    fn clamped(mut self) -> Settings {
        self.jpeg_quality = self.jpeg_quality.clamp(50, 100);
        self.thickness = self.thickness.clamp(1, 20);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::write;

    fn tmp() -> (tempfile::TempDir, std::path::PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("settings.json");
        (d, p)
    }

    #[test]
    fn video_defaults() {
        let s = Settings::default();
        assert_eq!(s.video_quality, VideoQuality::FullHd30);
        assert_eq!(s.mic, Some(String::new()));
        assert_eq!(s.system_audio, None);
        assert_eq!(s.camera, None);
        assert_eq!(s.cam_size, CamSize::M);
        assert!(s.record_immediately && s.mute_warning && !s.highlight_cursor && !s.highlight_clicks);
        assert!(s.video_dir.ends_with("RustShooter"));
        assert!(s.video_name.starts_with("Видео "));
    }

    #[test]
    fn old_json_gets_video_defaults() {
        let (_d, p) = tmp();
        write(&p, r#"{"silent": true, "format": "Jpeg"}"#).unwrap();
        let s = Settings::load_from(&p);
        assert!(s.silent);
        assert_eq!(s.video_quality, VideoQuality::FullHd30);
        assert_eq!(s.mic, Some(String::new()));
    }

    #[test]
    fn roundtrip() {
        let (_d, p) = tmp();
        let mut s = Settings::default();
        s.jpeg_quality = 75;
        s.save_to(&p).unwrap();
        assert_eq!(Settings::load_from(&p), s);
    }

    #[test]
    fn partial_json_uses_defaults() {
        let (_d, p) = tmp();
        write(&p, r#"{"silent":true,"unknown_field":1}"#).unwrap();
        let s = Settings::load_from(&p);
        assert!(s.silent);
        assert_eq!(s.jpeg_quality, 90);
        assert_eq!(s.hotkeys.region, "PrtScr");
    }

    #[test]
    fn broken_json_keeps_backup() {
        let (_d, p) = tmp();
        write(&p, "{not json").unwrap();
        assert_eq!(Settings::load_from(&p), Settings::default());
        assert!(p.with_extension("json.bak").exists());
    }

    #[test]
    fn missing_file_is_default() {
        let (_d, p) = tmp();
        assert_eq!(Settings::load_from(&p), Settings::default());
    }

    #[test]
    fn jpeg_quality_clamped() {
        let (_d, p) = tmp();
        write(&p, r#"{"jpeg_quality":10,"thickness":99}"#).unwrap();
        let s = Settings::load_from(&p);
        assert_eq!(s.jpeg_quality, 50);
        assert_eq!(s.thickness, 20);
    }

    #[test]
    fn defaults_match_spec() {
        let s = Settings::default();
        assert_eq!(s.hotkeys.window, "Alt+PrtScr");
        assert_eq!(s.hotkeys.monitor, "Shift+PrtScr");
        assert_eq!(s.hotkeys.desktop, "Ctrl+PrtScr");
        assert_eq!(s.hotkeys.record, "Ctrl+Shift+PrtScr");
        assert_eq!(s.hotkeys.pause, "Shift+Pause");
        assert_eq!(s.hotkeys.draw, "Ctrl+Shift+D");
        assert!(s.autostart && s.always_editor && s.show_cursor && !s.silent);
        assert_eq!(s.format, ImageFormat::Png);
        assert!(s.shots_dir.ends_with("RustShooter"));
    }

    #[test]
    fn remembered_area_clamped() {
        let a = Area { monitor: "X".into(), x: 1800, y: 1000, w: 400, h: 300 };
        let c = a.clamp_to(1920, 1080).unwrap();
        assert!(c.x as u32 + c.w <= 1920 && c.y as u32 + c.h <= 1080);
        assert!(Area { monitor: "X".into(), x: 5000, y: 0, w: 10, h: 10 }.clamp_to(1920, 1080).is_none());
    }
}
