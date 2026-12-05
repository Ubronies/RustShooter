//! Глобальные горячие клавиши и «две кнопки мыши». Всё живёт в отдельном потоке со своей очередью
//! сообщений: RegisterHotKey(NULL) шлёт WM_HOTKEY этому потоку, хук мыши тоже требует цикл сообщений.
use crate::settings::Hotkeys;
use std::cell::{Cell, RefCell};
use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Combo { pub mods: u32, pub vk: u32 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action { Region, Window, Monitor, Desktop, Record, Pause, Draw }

const MODS: &[(u32, &str)] = &[(MOD_CONTROL, "Ctrl"), (MOD_ALT, "Alt"), (MOD_SHIFT, "Shift"), (MOD_WIN, "Win")];

fn key_name(vk: u32) -> Option<String> {
    let named: &[(u16, &str)] = &[
        (VK_SNAPSHOT, "PrtScr"), (VK_PAUSE, "Pause"), (VK_SPACE, "Space"), (VK_INSERT, "Ins"), (VK_DELETE, "Del"),
        (VK_HOME, "Home"), (VK_END, "End"), (VK_PRIOR, "PgUp"), (VK_NEXT, "PgDn"),
    ];
    if let Some((_, n)) = named.iter().find(|(v, _)| *v as u32 == vk) { return Some(n.to_string()); }
    match vk {
        0x30..=0x39 | 0x41..=0x5A => Some(char::from(vk as u8).to_string()),
        v if (VK_F1 as u32..=VK_F24 as u32).contains(&v) => Some(format!("F{}", v - VK_F1 as u32 + 1)),
        _ => None,
    }
}

fn key_vk(name: &str) -> Option<u32> {
    let up = name.to_ascii_uppercase();
    (0u32..256).find(|&vk| key_name(vk).is_some_and(|n| n.to_ascii_uppercase() == up))
}

/// "Ctrl+Shift+PrtScr" → Combo; регистр и порядок модификаторов не важны.
pub fn parse(s: &str) -> Option<Combo> {
    let mut mods = 0;
    let mut vk = None;
    for part in s.split('+').map(str::trim) {
        if let Some((m, _)) = MODS.iter().find(|(_, n)| n.eq_ignore_ascii_case(part)) { mods |= m; continue; }
        if vk.is_some() { return None; }
        vk = Some(key_vk(part)?);
    }
    Some(Combo { mods, vk: vk? })
}

/// Обратно в строку, порядок всегда Ctrl+Alt+Shift+Win+Клавиша.
pub fn format(c: &Combo) -> String {
    let mut parts: Vec<String> = MODS.iter().filter(|(m, _)| c.mods & m != 0).map(|(_, n)| n.to_string()).collect();
    parts.push(key_name(c.vk).unwrap_or_else(|| format!("0x{:02X}", c.vk)));
    parts.join("+")
}

/// Для поля записи сочетания: одиночный модификатор или клавиша без имени — ещё не сочетание.
pub fn from_key_event(mods: u32, vk: u32) -> Option<Combo> {
    key_name(vk)?;
    Some(Combo { mods: mods & (MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_WIN), vk })
}

// ---- поток горячих клавиш ----

type Job = Box<dyn FnOnce() + Send>;
struct Worker { thread: u32, jobs: Mutex<Vec<Job>> }
type Handler = Box<dyn Fn(Action) + Send + Sync>;
static WORKER: OnceLock<Worker> = OnceLock::new();
static HANDLER: OnceLock<Handler> = OnceLock::new();
const WM_JOB: u32 = WM_APP + 10;

thread_local! {
    static REGISTERED: RefCell<Vec<(i32, Action)>> = const { RefCell::new(Vec::new()) };
    static MOUSE: Cell<(bool, bool)> = const { Cell::new((false, false)) };
    static HOOK: Cell<HHOOK> = const { Cell::new(std::ptr::null_mut()) };
    static DOWN: Cell<Chord> = const { Cell::new(Chord { left: None, right: None, eat_left: false, eat_right: false }) };
}

/// Запустить поток (один раз за процесс). События уходят в `on_action` из этого потока:
/// в UI их передаёт вызывающий (slint::invoke_from_event_loop).
pub fn start(on_action: impl Fn(Action) + Send + Sync + 'static) {
    let _ = HANDLER.set(Box::new(on_action));
    WORKER.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new().name("hotkeys".into()).spawn(move || {
            // SAFETY: MSG — простая C-структура
            let mut msg: MSG = unsafe { std::mem::zeroed() };
            // SAFETY: создаём очередь потока до того, как кто-то пошлёт ему сообщение
            unsafe { PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE) };
            tx.send(unsafe { GetCurrentThreadId() }).unwrap();
            // SAFETY: стандартный цикл сообщений потока
            while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
                match msg.message {
                    WM_HOTKEY => fire_id(msg.wParam as i32),
                    WM_JOB => {
                        let jobs = std::mem::take(&mut *WORKER.get().unwrap().jobs.lock().unwrap());
                        for j in jobs { j(); }
                    }
                    _ => {}
                }
            }
        }).expect("поток горячих клавиш");
        Worker { thread: rx.recv().unwrap(), jobs: Mutex::new(Vec::new()) }
    });
}

fn fire(a: Action) { if let Some(h) = HANDLER.get() { h(a); } }

fn fire_id(id: i32) {
    let a = REGISTERED.with(|r| r.borrow().iter().find(|(i, _)| *i == id).map(|(_, a)| *a));
    if let Some(a) = a { fire(a); }
}

/// Выполнить на потоке горячих клавиш и дождаться результата.
fn on_worker<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> R {
    let w = WORKER.get().expect("hotkeys::start не вызван");
    let (tx, rx) = mpsc::channel();
    w.jobs.lock().unwrap().push(Box::new(move || { let _ = tx.send(f()); }));
    // SAFETY: поток жив всё время работы программы, очередь создана в start
    unsafe { PostThreadMessageW(w.thread, WM_JOB, 0, 0) };
    rx.recv().expect("поток горячих клавиш остановился")
}

/// Снять старые и зарегистрировать все непустые сочетания. Ошибка — у конкретного действия (занято, не разобрано).
pub fn register_all(h: &Hotkeys) -> Vec<(Action, Result<(), String>)> {
    let list: Vec<(Action, String)> = [
        (Action::Region, &h.region), (Action::Window, &h.window), (Action::Monitor, &h.monitor),
        (Action::Desktop, &h.desktop), (Action::Record, &h.record), (Action::Pause, &h.pause), (Action::Draw, &h.draw),
    ].into_iter().filter(|(_, s)| !s.trim().is_empty()).map(|(a, s)| (a, s.clone())).collect();
    on_worker(move || {
        unregister_here();
        list.into_iter().enumerate().map(|(i, (a, s))| {
            let Some(c) = parse(&s) else { return (a, Err(format!("Не понимаю сочетание «{s}»"))) };
            let id = i as i32 + 1;
            // SAFETY: NULL-окно — WM_HOTKEY придёт в очередь этого потока
            if unsafe { RegisterHotKey(std::ptr::null_mut(), id, c.mods | MOD_NOREPEAT, c.vk) } == 0 {
                return (a, Err("Занято другой программой".into()));
            }
            REGISTERED.with(|r| r.borrow_mut().push((id, a)));
            (a, Ok(()))
        }).collect()
    })
}

fn unregister_here() {
    REGISTERED.with(|r| for (id, _) in r.borrow_mut().drain(..) {
        // SAFETY: id зарегистрирован этим же потоком
        unsafe { UnregisterHotKey(std::ptr::null_mut(), id) };
    });
}

pub fn unregister_all() { on_worker(unregister_here); }

/// ЛКМ+ПКМ одновременно: без модификаторов — скриншот области, с Ctrl+Shift — запись видео.
pub fn set_mouse_both(screenshot: bool, video: bool) {
    on_worker(move || {
        MOUSE.with(|m| m.set((screenshot, video)));
        let hook = HOOK.with(Cell::get);
        if (screenshot || video) && hook.is_null() {
            // SAFETY: низкоуровневый хук ставится на поток с циклом сообщений (этот)
            HOOK.with(|h| h.set(unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), std::ptr::null_mut(), 0) }));
        } else if !(screenshot || video) && !hook.is_null() {
            // SAFETY: хук наш
            unsafe { UnhookWindowsHookEx(hook) };
            HOOK.with(|h| h.set(std::ptr::null_mut()));
        }
    });
}

fn held(vk: u16) -> bool {
    // SAFETY: чтение состояния клавиши
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

/// Состояние сочетания ЛКМ+ПКМ: когда нажата каждая кнопка и чьё нажатие съели.
#[derive(Clone, Copy, Default)]
struct Chord { left: Option<Instant>, right: Option<Instant>, eat_left: bool, eat_right: bool }

impl Chord {
    /// Одно событие мыши → (съесть ли его, сработавшее действие). Съедаем только нажатие второй кнопки
    /// и её же отпускание: первая кнопка программе уже досталась, её отпускание тоже должно дойти.
    fn step(&mut self, msg: u32, now: Instant, shot: bool, video: bool, ctrl_shift: bool) -> (bool, Option<Action>) {
        const CHORD_MS: u128 = 150;
        let left = matches!(msg, WM_LBUTTONDOWN | WM_LBUTTONUP);
        match msg {
            WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
                let other = if left { self.right } else { self.left };
                *(if left { &mut self.left } else { &mut self.right }) = Some(now);
                if !other.is_some_and(|t| now.duration_since(t).as_millis() <= CHORD_MS) { return (false, None); }
                let action = if ctrl_shift && video { Some(Action::Record) } else if !ctrl_shift && shot { Some(Action::Region) } else { None };
                if action.is_some() { *(if left { &mut self.eat_left } else { &mut self.eat_right }) = true; }
                (action.is_some(), action)
            }
            WM_LBUTTONUP | WM_RBUTTONUP => {
                *(if left { &mut self.left } else { &mut self.right }) = None;
                (std::mem::take(if left { &mut self.eat_left } else { &mut self.eat_right }), None)
            }
            _ => (false, None),
        }
    }
}

unsafe extern "system" fn mouse_proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        let (shot, video) = MOUSE.with(Cell::get);
        let mut c = DOWN.with(Cell::get);
        let (eat, action) = c.step(w as u32, Instant::now(), shot, video, held(VK_CONTROL) && held(VK_SHIFT));
        DOWN.with(|d| d.set(c));
        if let Some(a) = action { fire(a); }
        if eat { return 1; } // нажатие ушло на сочетание — программам под курсором его не отдаём
    }
    // SAFETY: передаём дальше по цепочке хуков
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, w, l) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Hotkeys;

    #[test]
    fn parse_roundtrip() {
        for s in ["PrtScr", "Alt+PrtScr", "Ctrl+Shift+PrtScr", "Shift+Pause", "Ctrl+Shift+D", "Win+F12", "Ctrl+Alt+7"] {
            assert_eq!(format(&parse(s).unwrap()), s);
        }
    }

    #[test]
    fn parse_normalizes_order() { assert_eq!(format(&parse("Shift+Ctrl+d").unwrap()), "Ctrl+Shift+D"); }

    #[test]
    fn parse_rejects() {
        assert!(parse("").is_none());
        assert!(parse("Ctrl+").is_none());
        assert!(parse("Ctrl+Банан").is_none());
        assert!(parse("Ctrl+Shift").is_none());
    }

    #[test]
    fn chord_eats_only_second_button() {
        let t0 = Instant::now();
        let ms = |n| t0 + std::time::Duration::from_millis(n);
        let mut c = Chord::default();
        // левая нажата — уходит программе
        assert_eq!(c.step(WM_LBUTTONDOWN, ms(0), true, false, false), (false, None));
        // правая через 50 мс — сочетание, её нажатие съедаем
        assert_eq!(c.step(WM_RBUTTONDOWN, ms(50), true, false, false), (true, Some(Action::Region)));
        // отпускание левой программе нужно, иначе у неё «залипнет» кнопка
        assert_eq!(c.step(WM_LBUTTONUP, ms(90), true, false, false).0, false);
        // отпускание правой — съедаем, раз съели её нажатие
        assert_eq!(c.step(WM_RBUTTONUP, ms(100), true, false, false).0, true);
        // дальше обычный клик правой не трогаем
        assert_eq!(c.step(WM_RBUTTONDOWN, ms(900), true, false, false), (false, None));
        assert_eq!(c.step(WM_RBUTTONUP, ms(950), true, false, false).0, false);
    }

    #[test]
    fn modifier_only_is_none() {
        assert!(from_key_event(MOD_CONTROL, VK_CONTROL as u32).is_none());
        assert!(from_key_event(0, VK_LSHIFT as u32).is_none());
        assert_eq!(format(&from_key_event(MOD_CONTROL, VK_SNAPSHOT as u32).unwrap()), "Ctrl+PrtScr");
    }

    // Регистрации глобальны для процесса: тесты с ними не должны идти параллельно.
    static SERIAL: Mutex<()> = Mutex::new(());

    #[test]
    fn register_conflict_reports() {
        let _g = SERIAL.lock().unwrap();
        start(|_| {});
        let c = parse("Ctrl+Alt+F23").unwrap();
        // чужая регистрация того же сочетания — на этом потоке, без окна
        assert_ne!(unsafe { RegisterHotKey(std::ptr::null_mut(), 0x7000, c.mods, c.vk) }, 0);
        let hk = Hotkeys { region: "Ctrl+Alt+F23".into(), window: "Ctrl+Alt+F22".into(), ..Hotkeys::default() };
        let r = register_all(&hk);
        unsafe { UnregisterHotKey(std::ptr::null_mut(), 0x7000) };
        unregister_all();
        assert!(r.iter().any(|(a, e)| *a == Action::Region && e.is_err()));
        assert!(r.iter().any(|(a, e)| *a == Action::Window && e.is_ok()));
    }

    #[test]
    fn empty_hotkey_is_skipped() {
        let _g = SERIAL.lock().unwrap();
        start(|_| {});
        let hk = Hotkeys { region: String::new(), window: "Ctrl+Alt+F21".into(), monitor: String::new(), desktop: String::new(), record: String::new(), pause: String::new(), draw: String::new() };
        let r = register_all(&hk);
        unregister_all();
        assert_eq!(r.len(), 1);
    }
}
