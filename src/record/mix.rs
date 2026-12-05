//! Микшер: микрофон + системный звук (48 кГц стерео f32, interleaved) → одна дорожка i16.
use std::collections::VecDeque;

/// 100 мс стерео при 48 кГц: больше этого в очереди источника не копим.
const BACKLOG: usize = 2 * 4_800;

/// Забрать из очереди источника до `frames` стереокадров; что осталось сверх 100 мс — выкинуть (часы устройства спешат).
pub fn take(q: &mut VecDeque<f32>, frames: usize) -> Vec<f32> {
    let out: Vec<f32> = q.drain(..(frames * 2).min(q.len())).collect();
    if q.len() > BACKLOG { q.drain(..q.len() - BACKLOG); }
    out
}

/// `frames` стереокадров; нет источника, он короче или микрофон заглушён — на его месте тишина.
pub fn mix(mic: Option<&[f32]>, sys: Option<&[f32]>, mic_muted: bool, frames: usize) -> Vec<i16> {
    let mic = if mic_muted { None } else { mic };
    let at = |b: Option<&[f32]>, i: usize| b.and_then(|b| b.get(i)).copied().unwrap_or(0.0);
    (0..frames * 2).map(|i| ((at(mic, i) + at(sys, i)).clamp(-1.0, 1.0) * i16::MAX as f32) as i16).collect()
}

/// Пиковый уровень буфера (0..1) — для «говорите в выключенный микрофон».
pub fn level(buf: &[f32]) -> f32 { buf.iter().fold(0.0, |m, v| m.max(v.abs())) }

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    #[test]
    fn sums_and_clips() {
        let a = [0.8f32; 4];
        assert_eq!(mix(Some(&a), Some(&a), false, 2), vec![i16::MAX; 4]);
        let n = [-0.8f32; 4];
        assert_eq!(mix(Some(&n), Some(&n), false, 2), vec![-i16::MAX; 4]);
    }

    #[test]
    fn missing_source_is_silence() {
        let a = [0.5f32; 4];
        assert_eq!(mix(Some(&a), None, false, 2), vec![16383; 4]);
        assert_eq!(mix(None, None, false, 3), vec![0; 6]);
        // источник отдал меньше, чем нужно, — хвост тишиной
        assert_eq!(mix(Some(&a[..2]), None, false, 2), vec![16383, 16383, 0, 0]);
    }

    #[test]
    fn muted_mic_not_mixed() {
        let m = [0.5f32; 4];
        let s = [0.25f32; 4];
        assert_eq!(mix(Some(&m), Some(&s), true, 2), vec![8191; 4]);
    }

    #[test]
    fn take_pads_and_trims_backlog() {
        let mut q: VecDeque<f32> = (0..6).map(|v| v as f32).collect();
        assert_eq!(take(&mut q, 2), vec![0.0, 1.0, 2.0, 3.0]);
        assert_eq!(take(&mut q, 2), vec![4.0, 5.0]);
        // хвост больше 100 мс за запросом — старое выкидываем, чтобы звук не отставал
        let mut q: VecDeque<f32> = std::iter::repeat_n(1.0, 2 * 10_000).collect();
        take(&mut q, 480);
        assert_eq!(q.len(), 2 * 4_800);
    }

    #[test]
    fn level_is_peak() {
        assert_eq!(level(&[0.1, -0.7, 0.3]), 0.7);
        assert_eq!(level(&[]), 0.0);
    }
}
