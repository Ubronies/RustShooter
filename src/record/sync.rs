//! Звук в кодировщике подписывается счётчиком сэмплов: держим его равным активному времени.

/// Сколько аудиокадров досыпать тишиной (>0) или выкинуть (<0), чтобы звук совпал с часами.
/// Расхождение до 20 мс не трогаем: иначе правки на каждом буфере.
pub fn audio_fix(sent_frames: u64, active_ticks: i64, rate: u32) -> i64 {
    let want = (active_ticks.max(0) as i128 * rate as i128 / 10_000_000) as i64;
    let diff = want - sent_frames as i64;
    if diff.abs() * 50 <= rate as i64 { 0 } else { diff }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pads_and_drops_to_match_clock() {
        assert_eq!(audio_fix(48_000, 10_000_000, 48_000), 0);
        assert_eq!(audio_fix(40_000, 10_000_000, 48_000), 8_000);
        assert_eq!(audio_fix(50_000, 10_000_000, 48_000), -2_000);
        // расхождение 10 мс — в пределах порога
        assert_eq!(audio_fix(47_520, 10_000_000, 48_000), 0);
    }
}
