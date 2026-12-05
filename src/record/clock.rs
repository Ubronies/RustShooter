//! Часы записи без пауз. Время — тики по 100 нс (как у Media Foundation), передаётся снаружи.

pub struct Clock {
    start: i64,
    /// сколько всего простояли на паузе (уже закрытые паузы)
    paused_total: i64,
    /// начало текущей паузы
    paused_at: Option<i64>,
}

impl Clock {
    pub fn new(now: i64) -> Clock { Clock { start: now, paused_total: 0, paused_at: None } }
    pub fn paused(&self) -> bool { self.paused_at.is_some() }
    pub fn pause(&mut self, now: i64) { self.paused_at.get_or_insert(now); }
    pub fn resume(&mut self, now: i64) {
        if let Some(t) = self.paused_at.take() { self.paused_total += now - t; }
    }
    /// Время записи без пауз; на паузе стоит на месте.
    pub fn active(&self, now: i64) -> i64 {
        now.min(self.paused_at.unwrap_or(now)) - self.start - self.paused_total
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paused_time_excluded() {
        let mut c = Clock::new(0);
        c.pause(10_000_000);
        assert!(c.paused());
        assert_eq!(c.active(25_000_000), 10_000_000);
        c.pause(20_000_000); // повторная пауза ничего не меняет
        c.resume(30_000_000);
        assert!(!c.paused());
        assert_eq!(c.active(40_000_000), 20_000_000);
        c.resume(41_000_000); // повторное продолжение тоже
        assert_eq!(c.active(50_000_000), 30_000_000);
    }
}
