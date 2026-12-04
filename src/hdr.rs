//! HDR → обычная картинка. На HDR-мониторе захват отдаёт scRGB: линейный свет в half-float,
//! где 1.0 = 80 нит, а белое окно Windows = «Яркость SDR-контента» / 80. Делим на этот уровень,
//! всё ярче белого сжимаем с сохранением оттенка и кодируем в sRGB.
use image::RgbaImage;

/// half-float (IEEE 754 binary16) → f32.
pub fn f16_to_f32(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = ((h >> 10) & 0x1F) as i32;
    let man = (h & 0x3FF) as f32;
    sign * match exp {
        0 => man * 2f32.powi(-24),
        31 => if man == 0.0 { f32::INFINITY } else { f32::NAN },
        e => (1.0 + man / 1024.0) * 2f32.powi(e - 15),
    }
}

fn srgb_exact(l: f32) -> u8 {
    let v = if l <= 0.003_130_8 { 12.92 * l } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 };
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

const LUT_N: usize = 8192;

/// Линейное [0..1] → sRGB по таблице: powf на каждый канал 4K-кадра — это секунда в отладке.
fn srgb(l: f32) -> u8 {
    static LUT: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    let t = LUT.get_or_init(|| (0..=LUT_N).map(|i| srgb_exact(i as f32 / LUT_N as f32)).collect());
    t[(l.clamp(0.0, 1.0) * LUT_N as f32).round() as usize]
}

/// half → f32 по таблице на все 65536 значений.
fn f16_fast(h: u16) -> f32 {
    static LUT: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();
    LUT.get_or_init(|| (0..=u16::MAX).map(f16_to_f32).collect())[h as usize]
}

/// Один пиксель scRGB → sRGB. `sdr_white` — уровень белого в единицах scRGB (нит / 80).
pub fn tonemap(rgb: [f32; 3], sdr_white: f32) -> [u8; 3] {
    let w = if sdr_white > 0.0 { sdr_white } else { 1.0 };
    // отрицательные — цвета шире sRGB: обрезаем (NaN тоже сюда)
    let c = rgb.map(|v| if v.is_finite() { (v / w).max(0.0) } else { 0.0 });
    // ярче белого — делим все каналы на самый яркий: оттенок сохраняется, белое окно остаётся белым
    let peak = c[0].max(c[1]).max(c[2]);
    let c = if peak > 1.0 { c.map(|v| v / peak) } else { c };
    c.map(srgb)
}

/// Буфер RGBA16F (8 байт на пиксель, строки по `row_pitch` байт) → RGBA8. Строки делим между ядрами:
/// 4K-кадр в один поток — десятки миллисекунд, а это задержка перед появлением оверлея.
pub fn hdr_to_rgba8(data: &[u8], width: u32, height: u32, row_pitch: usize, sdr_white: f32) -> RgbaImage {
    let (w, h) = (width as usize, height as usize);
    let mut out = vec![0u8; w * h * 4];
    if w == 0 || h == 0 { return RgbaImage::new(width, height); }
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(16);
    let rows_per = h.div_ceil(threads);
    std::thread::scope(|sc| {
        for (i, chunk) in out.chunks_mut(rows_per * w * 4).enumerate() {
            sc.spawn(move || {
                for (r, dst_row) in chunk.chunks_exact_mut(w * 4).enumerate() {
                    let src = &data[(i * rows_per + r) * row_pitch..];
                    for (x, d) in dst_row.chunks_exact_mut(4).enumerate() {
                        let p = &src[x * 8..x * 8 + 8];
                        let ch = |k: usize| f16_fast(u16::from_le_bytes([p[k * 2], p[k * 2 + 1]]));
                        let [r, g, b] = tonemap([ch(0), ch(1), ch(2)], sdr_white);
                        d.copy_from_slice(&[r, g, b, 255]);
                    }
                }
            });
        }
    });
    RgbaImage::from_raw(width, height, out).expect("размер буфера совпадает")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Только для тестов: f32 → half (нормальные числа, без округления до чётного).
    fn f32_to_f16_bits(v: f32) -> u16 {
        if v == 0.0 { return 0; }
        let sign = if v < 0.0 { 0x8000 } else { 0 };
        let a = v.abs();
        let e = a.log2().floor() as i32;
        let man = ((a / 2f32.powi(e) - 1.0) * 1024.0).round() as u16;
        sign | (((e + 15) as u16) << 10) | (man & 0x3FF)
    }

    fn f16(v: f32) -> [u8; 2] { f32_to_f16_bits(v).to_le_bytes() }
    fn px(r: f32, g: f32, b: f32) -> Vec<u8> { [f16(r), f16(g), f16(b), f16(1.0)].concat() }

    #[test]
    fn f16_decode() {
        for v in [0.0f32, 1.0, 0.5, 2.5, 10.0, -0.25] { assert!((f16_to_f32(f32_to_f16_bits(v)) - v).abs() < 1e-3, "{v}"); }
    }

    #[test]
    fn sdr_white_is_255() { assert_eq!(tonemap([1.0, 1.0, 1.0], 1.0), [255, 255, 255]); }

    #[test]
    fn white_level_scales() {
        // «Яркость SDR-контента» 200 нит → белое окно в scRGB = 2.5
        assert_eq!(tonemap([2.5, 2.5, 2.5], 2.5), [255, 255, 255]);
        let g = tonemap([0.2140 * 2.5; 3], 2.5)[0];
        assert!((126..=130).contains(&g), "{g}");
    }

    #[test]
    fn mid_gray_srgb() {
        let g = tonemap([0.2140; 3], 1.0)[0]; // линейные 0.214 = sRGB 128
        assert!((126..=130).contains(&g), "{g}");
    }

    #[test]
    fn highlight_keeps_hue() {
        // яркий оранжевый выше белого: не превращаться в жёлтый от обрезки каналов по отдельности
        let [r, g, b] = tonemap([8.0, 2.0, 0.0], 1.0);
        assert_eq!(r, 255);
        assert!(g < 160 && b == 0, "{r} {g} {b}");
    }

    #[test]
    fn srgb_lut_matches_exact() {
        for i in 0..=10_000 { let l = i as f32 / 10_000.0; assert!((srgb(l) as i32 - srgb_exact(l) as i32).abs() <= 1, "{l}"); }
    }

    #[test]
    fn negative_wide_gamut_clamped() { assert_eq!(tonemap([-0.1, 0.0, 1.0], 1.0)[0], 0); }

    #[test]
    fn buffer_converts() {
        let data = [px(1.0, 0.0, 0.0), px(0.0, 0.0, 0.0)].concat();
        let img = hdr_to_rgba8(&data, 2, 1, 2 * 8, 1.0);
        assert_eq!(img.get_pixel(0, 0).0, [255, 0, 0, 255]);
        assert_eq!(img.get_pixel(1, 0).0, [0, 0, 0, 255]);
    }

    #[test]
    fn buffer_respects_row_pitch() {
        // строка с хвостом выравнивания: 1 пиксель + 8 байт мусора
        let data = [px(1.0, 1.0, 1.0), vec![0xFF; 8], px(0.0, 0.0, 0.0), vec![0xFF; 8]].concat();
        let img = hdr_to_rgba8(&data, 1, 2, 16, 1.0);
        assert_eq!(img.get_pixel(0, 1).0, [0, 0, 0, 255]);
    }
}
