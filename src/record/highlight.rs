//! Подсветка курсора и кликов в видео: чистая часть (анимация волны).

/// Волна клика: `t` от 0 до 1 (300 мс) → радиус в px и непрозрачность.
pub fn ring(t: f32) -> (f32, f32) {
    let t = t.clamp(0.0, 1.0);
    // быстро расходится и замедляется к концу
    (12.0 + 32.0 * (1.0 - (1.0 - t) * (1.0 - t)), 1.0 - t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_grows_and_fades() {
        assert_eq!(ring(0.0), (12.0, 1.0));
        assert_eq!(ring(1.0), (44.0, 0.0));
        let mut prev = ring(0.0);
        for i in 1..=10 {
            let r = ring(i as f32 / 10.0);
            assert!(r.0 > prev.0 && r.1 < prev.1, "{r:?} после {prev:?}");
            prev = r;
        }
    }
}
