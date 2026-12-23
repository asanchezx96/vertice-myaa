//! Thin, safe wrappers over the Win32 calls the app needs: process liveness and per-user
//! registry keys (Run, Explorer context menu). All unsafe code lives here.
#![cfg(windows)]

use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, STILL_ACTIVE};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE,
    REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

use crate::util::{AppError, Result};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

// ---------------- windows ----------------

/// Moves and resizes a window of the app at the same time, in physical pixels.
pub fn place_window(window: *mut core::ffi::c_void, x: i32, y: i32, w: i32, h: i32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOZORDER};
    // SAFETY: only takes plain values; with a window that is gone it does nothing.
    unsafe {
        SetWindowPos(window, null_mut(), x, y, w, h, SWP_NOACTIVATE | SWP_NOZORDER | SWP_ASYNCWINDOWPOS);
    }
}

/// The title of the window the user has in front.
pub fn front_title() -> String {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowTextW};
    let mut buf = [0u16; 512];
    // SAFETY: the length is the one of the buffer; with no window it writes nothing.
    let n = unsafe { GetWindowTextW(GetForegroundWindow(), buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// How long it has been since the user touched the keyboard or the mouse.
pub fn idle() -> std::time::Duration {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut i = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: the structure carries its own size, as the call asks.
    let ms = unsafe {
        if GetLastInputInfo(&mut i) == 0 {
            0
        } else {
            GetTickCount().wrapping_sub(i.dwTime)
        }
    };
    std::time::Duration::from_millis(u64::from(ms))
}

// ---------------- processes ----------------

pub fn process_alive(pid: u32) -> bool {
    // SAFETY: plain handle open/query/close.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut code = 0u32;
        let ok = GetExitCodeProcess(h, &mut code) != 0 && code == STILL_ACTIVE as u32;
        CloseHandle(h);
        ok
    }
}

// ---------------- HKCU\...\Run (start with Windows) ----------------

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

fn open_run(access: u32) -> Option<HKEY> {
    let k = wide(RUN_KEY);
    let mut h: HKEY = null_mut();
    let r = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, k.as_ptr(), 0, access, &mut h) };
    (r == ERROR_SUCCESS).then_some(h)
}

pub fn run_get(name: &str) -> Option<String> {
    let h = open_run(KEY_QUERY_VALUE)?;
    let n = wide(name);
    let mut buf = vec![0u16; 2048];
    let mut size = (buf.len() * 2) as u32;
    let r = unsafe { RegQueryValueExW(h, n.as_ptr(), null(), null_mut(), buf.as_mut_ptr() as _, &mut size) };
    unsafe { RegCloseKey(h) };
    if r != ERROR_SUCCESS {
        return None;
    }
    buf.truncate(size as usize / 2);
    Some(String::from_utf16_lossy(&buf).trim_end_matches('\0').to_string())
}

pub fn run_set(name: &str, command: Option<&str>) -> Result<()> {
    let h = open_run(KEY_SET_VALUE).ok_or(crate::i18n::tr("Could not open the registry", "No se pudo abrir el registro"))?;
    let n = wide(name);
    let r = match command {
        Some(cmd) => {
            let v = wide(cmd);
            unsafe { RegSetValueExW(h, n.as_ptr(), 0, REG_SZ, v.as_ptr() as _, (v.len() * 2) as u32) }
        }
        None => unsafe { RegDeleteValueW(h, n.as_ptr()) },
    };
    unsafe { RegCloseKey(h) };
    if r != ERROR_SUCCESS && command.is_some() {
        return Err("No se pudo escribir en el registro".into());
    }
    Ok(())
}

/// Reads a string value under HKCU\`key` ("" = the key's default value).
pub fn reg_get(key: &str, name: &str) -> Option<String> {
    let k = wide(key);
    let mut h: HKEY = null_mut();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, k.as_ptr(), 0, KEY_QUERY_VALUE, &mut h) } != ERROR_SUCCESS {
        return None;
    }
    let n = wide(name);
    let mut buf = vec![0u16; 2048];
    let mut size = (buf.len() * 2) as u32;
    let r = unsafe { RegQueryValueExW(h, n.as_ptr(), null(), null_mut(), buf.as_mut_ptr() as _, &mut size) };
    unsafe { RegCloseKey(h) };
    if r != ERROR_SUCCESS {
        return None;
    }
    buf.truncate(size as usize / 2);
    Some(String::from_utf16_lossy(&buf).trim_end_matches('\0').to_string())
}

/// Creates HKCU\`key` if needed and writes string values into it ("" = default value).
pub fn reg_set(key: &str, values: &[(&str, &str)]) -> Result<()> {
    let k = wide(key);
    let mut h: HKEY = null_mut();
    let r = unsafe { RegCreateKeyExW(HKEY_CURRENT_USER, k.as_ptr(), 0, null(), REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, null(), &mut h, null_mut()) };
    if r != ERROR_SUCCESS {
        return Err(AppError(format!("{} {key}", crate::i18n::tr("Could not create the registry key", "No se pudo crear la clave del registro"))));
    }
    let mut ok = true;
    for (name, value) in values {
        let (n, v) = (wide(name), wide(value));
        ok &= unsafe { RegSetValueExW(h, n.as_ptr(), 0, REG_SZ, v.as_ptr() as _, (v.len() * 2) as u32) } == ERROR_SUCCESS;
    }
    unsafe { RegCloseKey(h) };
    if ok {
        Ok(())
    } else {
        Err("No se pudo escribir en el registro".into())
    }
}

/// Deletes HKCU\`key` with everything under it (missing is fine).
pub fn reg_delete(key: &str) {
    let k = wide(key);
    unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, k.as_ptr()) };
}

/// Deletes one value under HKCU\`key` (missing is fine).
pub fn reg_delete_value(key: &str, name: &str) {
    let k = wide(key);
    let mut h: HKEY = null_mut();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, k.as_ptr(), 0, KEY_SET_VALUE, &mut h) } == ERROR_SUCCESS {
        let n = wide(name);
        unsafe {
            RegDeleteValueW(h, n.as_ptr());
            RegCloseKey(h);
        }
    }
}

// ---------------- what this computer has ----------------

/// Installed memory, in GB.
pub fn memory_gb() -> u32 {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY: the structure carries its own size, as the call asks.
    unsafe {
        let mut m: MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut m) == 0 {
            return 0;
        }
        (m.ullTotalPhys as f64 / 1_073_741_824.0).round() as u32
    }
}

/// Free space in the disk of `dir`, in GB.
pub fn free_gb(dir: &std::path::Path) -> u32 {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let d = wide(&dir.to_string_lossy());
    let mut free = 0u64;
    // SAFETY: the path ends in 0 and the only output is `free`.
    let ok = unsafe { GetDiskFreeSpaceExW(d.as_ptr(), &mut free, null_mut(), null_mut()) };
    if ok == 0 {
        0
    } else {
        (free / 1_073_741_824) as u32
    }
}

/// Name of the processor, "" if Windows does not say.
pub fn cpu_name() -> String {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let (k, n) = (wide(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"), wide("ProcessorNameString"));
    let mut buf = vec![0u16; 256];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: `size` is the size of the buffer in bytes.
    let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, k.as_ptr(), n.as_ptr(), RRF_RT_REG_SZ, null_mut(), buf.as_mut_ptr() as _, &mut size) };
    if r != ERROR_SUCCESS {
        return String::new();
    }
    buf.truncate(size as usize / 2);
    String::from_utf16_lossy(&buf).trim_end_matches('\0').split_whitespace().collect::<Vec<_>>().join(" ")
}
