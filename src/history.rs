//! История: последние снимки в %LOCALAPPDATA%\RustShooter\history, даже если сохранение в файл выключено.
use image::RgbaImage;
use std::path::{Path, PathBuf};

/// Сколько снимков хранить.
pub const KEEP: usize = 20;

pub fn dir() -> PathBuf { crate::winsys::known_folder_local_appdata().join("RustShooter").join("history") }

/// Снимки, новые первыми (имя файла — время снимка, поэтому сортировка по имени).
pub fn list_in(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).map(|d| d.flatten().map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"))).collect()).unwrap_or_default();
    v.sort();
    v.reverse();
    v
}

/// Положить снимок в историю и удалить старые сверх `KEEP`.
pub fn add_to(dir: &Path, img: &RgbaImage) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S-%3f").to_string();
    // суффикс одной ширины: несколько снимков за миллисекунду всё равно сортируются по порядку
    let path = (0..).map(|i| dir.join(format!("{stamp}-{i:03}.png"))).find(|p| !p.exists()).expect("бесконечный ряд");
    std::fs::write(&path, crate::output::encode(img, crate::settings::ImageFormat::Png, 90)?).map_err(|e| format!("{}: {e}", path.display()))?;
    for old in list_in(dir).into_iter().skip(KEEP) { let _ = std::fs::remove_file(old); }
    Ok(path)
}

/// В историю по умолчанию; ошибка не мешает основному сохранению.
/// Зовётся из фоновых потоков: два снимка подряд не должны делить имя и чистку старых.
pub fn add(img: &RgbaImage) {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _ = add_to(&dir(), img);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_newest_twenty() {
        let d = std::env::temp_dir().join(format!("rs-hist-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let img = RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 255]));
        let first = add_to(&d, &img).unwrap();
        let mut last = first.clone();
        for _ in 0..KEEP { last = add_to(&d, &img).unwrap(); }
        let l = list_in(&d);
        assert_eq!(l.len(), KEEP);
        assert_eq!(l[0], last, "новый — первым");
        assert!(!first.exists(), "самый старый удалён");
        assert_eq!(image::open(&l[0]).unwrap().to_rgba8(), img);
        let _ = std::fs::remove_dir_all(&d);
    }
}
