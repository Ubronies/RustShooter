//! Мелкие обёртки над Windows: известные папки, автозапуск, перехват PrtScr Ножницами.
use std::io;
use std::path::PathBuf;
use std::ptr::null_mut;
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::Shell::{FOLDERID_Pictures, FOLDERID_Videos, SHGetKnownFolderPath};
use windows_sys::core::GUID;

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

fn known_folder(id: &GUID) -> PathBuf {
    let mut p = null_mut();
    // SAFETY: p заполняет Shell, освобождаем CoTaskMemFree в любом случае (так велит MSDN)
    unsafe {
        let ok = SHGetKnownFolderPath(id, 0, null_mut(), &mut p) == 0;
        let path = if ok {
            let len = (0..).take_while(|&i| *p.add(i) != 0).count();
            Some(PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(p, len))))
        } else { None };
        CoTaskMemFree(p.cast());
        // нарочно: без Shell (служба, урезанная система) — профиль пользователя
        path.unwrap_or_else(|| PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()))
    }
}

pub fn known_folder_pictures() -> PathBuf { known_folder(&FOLDERID_Pictures) }
pub fn known_folder_videos() -> PathBuf { known_folder(&FOLDERID_Videos) }

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const KEYBOARD: &str = r"Control Panel\Keyboard";
const SNIP: &str = "PrintScreenKeyForSnippingEnabled";

fn check(r: u32) -> io::Result<()> {
    if r == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(r as i32)) }
}

/// Автозапуск через HKCU\...\Run; путь — к текущему exe, в кавычках.
pub fn set_autostart(on: bool) -> io::Result<()> {
    let (key, name) = (wide(RUN), wide("RustShooter"));
    // SAFETY: строки с NUL живут до конца вызова
    unsafe {
        if !on {
            let r = RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr());
            return if r == 2 /* ERROR_FILE_NOT_FOUND */ { Ok(()) } else { check(r) };
        }
        let exe = std::env::current_exe()?;
        let val = wide(&format!("\"{}\"", exe.display()));
        check(RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, val.as_ptr().cast(), (val.len() * 2) as u32))
    }
}

/// Windows отдаёт PrtScr Ножницам («Использовать клавишу PRINT SCREEN для открытия захвата экрана»).
pub fn snipping_prtscr_enabled() -> bool {
    let (key, val) = (wide(KEYBOARD), wide(SNIP));
    let (mut v, mut n) = (0u32, 4u32);
    // SAFETY: буфер на 4 байта под DWORD
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), val.as_ptr(), RRF_RT_REG_DWORD, null_mut(), (&mut v as *mut u32).cast(), &mut n) };
    // на Windows 11 без значения функция включена по умолчанию
    if r == 0 { v == 1 } else { true }
}

pub fn disable_snipping_prtscr() -> io::Result<()> {
    let (key, val) = (wide(KEYBOARD), wide(SNIP));
    let zero = 0u32;
    // SAFETY: DWORD по указателю, 4 байта
    check(unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), val.as_ptr(), REG_DWORD, (&zero as *const u32).cast(), 4) })
}
