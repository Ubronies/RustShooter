//! Звук в кодировщике подписывается счётчиком сэмплов: шлём ровно столько, сколько «должны» часам.

/// Сколько стереокадров звука отправить сейчас: активное время × частота минус уже отправленное.
pub fn frames_due(sent_frames: u64, active_ticks: i64, rate: u32) -> usize {
    let want = (active_ticks.max(0) as i128 * rate as i128 / 10_000_000) as i64;
    (want - sent_frames as i64).max(0) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn due_follows_clock() {
        assert_eq!(frames_due(0, 100_000, 48_000), 480);
        assert_eq!(frames_due(48_000, 10_000_000, 48_000), 0);
        assert_eq!(frames_due(40_000, 10_000_000, 48_000), 8_000);
        // ушли вперёд часов — ничего не шлём
        assert_eq!(frames_due(50_000, 10_000_000, 48_000), 0);
    }
}
