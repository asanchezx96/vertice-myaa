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
