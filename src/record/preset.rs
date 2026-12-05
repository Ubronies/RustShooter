//! Пресеты качества: предел размера, fps, битрейт.
use crate::settings::VideoQuality;

/// Макс. ширина, высота, кадров в секунду, битрейт (бит/с).
pub fn limits(q: VideoQuality) -> (u32, u32, u32, u32) {
    match q {
        VideoQuality::Hd720 => (1280, 720, 30, 5_000_000),
        VideoQuality::FullHd30 => (1920, 1080, 30, 8_000_000),
        VideoQuality::FullHd60 => (1920, 1080, 60, 12_000_000),
        VideoQuality::Qhd60 => (2560, 1440, 60, 20_000_000),
        VideoQuality::Uhd60 => (3840, 2160, 60, 40_000_000),
    }
}

/// Размер кадра в файле: не больше пресета, пропорции те же, стороны чётные (H.264) и не меньше 2.
pub fn fit(area: (u32, u32), q: VideoQuality) -> (u32, u32) {
    let (mw, mh, _, _) = limits(q);
    let (w, h) = (area.0.max(1) as u64, area.1.max(1) as u64);
    let (w, h) = if w <= mw as u64 && h <= mh as u64 { (w, h) }
        // упираемся в ту сторону, что вылезает сильнее; целочисленно — без дробных 1919.999
        else if w * mh as u64 >= h * mw as u64 { (mw as u64, h * mw as u64 / w) }
        else { (w * mh as u64 / h, mh as u64) };
    let even = |v: u64| ((v as u32) & !1).max(2);
    (even(w), even(h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_even_and_scaled() {
        assert_eq!(fit((1001, 555), VideoQuality::FullHd30), (1000, 554));
        assert_eq!(fit((3840, 2160), VideoQuality::FullHd30), (1920, 1080));
        assert_eq!(fit((3440, 1440), VideoQuality::FullHd30), (1920, 802));
        assert_eq!(fit((1, 1), VideoQuality::Hd720), (2, 2));
        // высокая узкая область упирается в высоту
        assert_eq!(fit((500, 2000), VideoQuality::Hd720), (180, 720));
    }

    #[test]
    fn limits_per_preset() {
        assert_eq!(limits(VideoQuality::FullHd30), (1920, 1080, 30, 8_000_000));
        assert_eq!(limits(VideoQuality::Uhd60), (3840, 2160, 60, 40_000_000));
    }
}
