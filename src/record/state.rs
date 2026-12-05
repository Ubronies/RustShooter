//! Что делает хоткей видео в каждом состоянии записи.
use crate::hotkeys::Action;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RecState {
    Idle,
    /// открыт оверлей выделения области
    Selecting,
    /// область выбрана, ждём «Старт» (запись не сразу)
    Ready,
    Recording,
    Paused,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Effect { OpenSelect, Start, Stop, Pause, Resume, ToggleDraw, Ignore }

/// Хоткеи видео. Скриншотные действия сюда не относятся — `Ignore`, их ведёт обычный поток.
pub fn next(s: RecState, a: Action) -> Effect {
    use RecState::*;
    match (a, s) {
        (Action::Record, Idle) => Effect::OpenSelect,
        (Action::Record, Ready) => Effect::Start,
        (Action::Record, Recording | Paused) => Effect::Stop,
        (Action::Pause, Recording) => Effect::Pause,
        (Action::Pause, Paused) => Effect::Resume,
        (Action::Draw, Recording | Paused) => Effect::ToggleDraw,
        _ => Effect::Ignore,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use RecState::*;

    #[test]
    fn hotkey_toggles() {
        assert_eq!(next(Idle, Action::Record), Effect::OpenSelect);
        assert_eq!(next(Selecting, Action::Record), Effect::Ignore);
        assert_eq!(next(Ready, Action::Record), Effect::Start);
        assert_eq!(next(Recording, Action::Record), Effect::Stop);
        assert_eq!(next(Paused, Action::Record), Effect::Stop);
        assert_eq!(next(Recording, Action::Pause), Effect::Pause);
        assert_eq!(next(Paused, Action::Pause), Effect::Resume);
        assert_eq!(next(Idle, Action::Pause), Effect::Ignore);
        assert_eq!(next(Recording, Action::Draw), Effect::ToggleDraw);
        assert_eq!(next(Paused, Action::Draw), Effect::ToggleDraw);
        assert_eq!(next(Idle, Action::Draw), Effect::Ignore);
        // скриншоты во время записи не мешают
        assert_eq!(next(Recording, Action::Region), Effect::Ignore);
    }
}
