//! Thin, safe wrappers over the Win32 calls the app needs: processes, the ports they have open and
//! per-user registry keys (Run, Explorer context menu). All unsafe code lives here.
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

/// A process that is running.
#[derive(Clone, Debug)]
pub struct Process {
    pub pid: u32,
    /// The one that started it, which may have ended: its number may be of another by now.
    pub parent: u32,
    /// "node.exe".
    pub name: String,
}

pub fn processes() -> Vec<Process> {
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    let mut out = Vec::new();
    // SAFETY: the structure carries its own size, as the call asks, and the handle is closed.
    unsafe {
        let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if h == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(h, &mut e) != 0;
        while more {
            let end = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            out.push(Process { pid: e.th32ProcessID, parent: e.th32ParentProcessID, name: String::from_utf16_lossy(&e.szExeFile[..end]) });
            more = Process32NextW(h, &mut e) != 0;
        }
        CloseHandle(h);
    }
    out
}

/// When a process started, in ms.
pub fn process_since(pid: u32) -> Option<i64> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::GetProcessTimes;
    // SAFETY: plain handle open/query/close; the outputs are of this function.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut t: [FILETIME; 4] = std::mem::zeroed();
        let [made, ended, kernel, user] = &mut t;
        let ok = GetProcessTimes(h, made, ended, kernel, user) != 0;
        CloseHandle(h);
        let since_1601 = (i64::from(t[0].dwHighDateTime) << 32) | i64::from(t[0].dwLowDateTime);
        ok.then(|| since_1601 / 10_000 - 11_644_473_600_000)
    }
}

/// The folder a process works in and the command it was started with. None of the ones Windows
/// does not let the user look at: its services and what runs as administrator.
pub fn process_place(pid: u32) -> Option<(String, String)> {
    use windows_sys::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation};
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::{PROCESS_QUERY_INFORMATION, PROCESS_VM_READ};

    fn read(h: HANDLE, at: usize, bytes: usize) -> Option<Vec<u8>> {
        let mut buf = vec![0u8; bytes];
        let mut n = 0usize;
        // SAFETY: writes in the buffer at most its length; a wrong address only makes it fail.
        let ok = unsafe { ReadProcessMemory(h, at as _, buf.as_mut_ptr() as _, bytes, &mut n) };
        (ok != 0 && n == bytes).then_some(buf)
    }
    let number = |h, at| Some(usize::from_ne_bytes(read(h, at, 8)?.try_into().ok()?));
    // A UNICODE_STRING: its length in bytes and, 8 bytes later, where the text is.
    let text = |h, at| {
        let bytes = u16::from_ne_bytes(read(h, at, 2)?.try_into().ok()?) as usize;
        let units: Vec<u16> = read(h, number(h, at + 8)?, bytes)?.as_chunks::<2>().0.iter().map(|c| u16::from_ne_bytes(*c)).collect();
        Some(String::from_utf16_lossy(&units))
    };
    // The places below are those of 64 bits.
    if std::mem::size_of::<usize>() != 8 {
        return None;
    }
    // SAFETY: plain handle open/query/close; the structure is six numbers, the second of them the
    // address of the block of the process.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut info = [0usize; 6];
        let ok = NtQueryInformationProcess(h, ProcessBasicInformation, info.as_mut_ptr() as _, std::mem::size_of_val(&info) as u32, null_mut()) == 0;
        let params = if ok && info[1] != 0 { number(h, info[1] + 0x20) } else { None };
        let found = params.and_then(|p| Some((text(h, p + 0x38)?, text(h, p + 0x70)?)));
        CloseHandle(h);
        found
    }
}

/// A port a process has open, waiting for whoever calls.
#[derive(Clone, Debug, PartialEq)]
pub struct Listener {
    pub port: u16,
    pub pid: u32,
    /// Only this computer can call it.
    pub local: bool,
}

/// The TCP ports that are open, by number.
pub fn listeners() -> Vec<Listener> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetExtendedTcpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER};
    use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};

    /// The rows of a table: how many there are and, after that number, the rows.
    fn rows<T: Copy>(family: u16) -> Vec<T> {
        let mut size = 0u32;
        // It may grow between asking how long it is and asking for it.
        for _ in 0..4 {
            let mut buf = vec![0u32; size as usize / 4 + 1];
            size = (buf.len() * 4) as u32;
            // SAFETY: `size` is the size of the buffer in bytes. The rows are plain numbers, aligned
            // to 4 like the buffer, and only the ones that fit in it are read.
            unsafe {
                if GetExtendedTcpTable(buf.as_mut_ptr() as _, &mut size, 0, u32::from(family), TCP_TABLE_OWNER_PID_LISTENER, 0) == ERROR_SUCCESS {
                    let fit = (buf.len() - 1) * 4 / std::mem::size_of::<T>();
                    return std::slice::from_raw_parts(buf.as_ptr().add(1) as *const T, (buf[0] as usize).min(fit)).to_vec();
                }
            }
        }
        Vec::new()
    }
    let port = |n: u32| u16::from_be(n as u16);
    let four = rows::<MIB_TCPROW_OWNER_PID>(AF_INET).into_iter().map(|r| Listener { port: port(r.dwLocalPort), pid: r.dwOwningPid, local: r.dwLocalAddr & 0xff == 127 });
    let six = rows::<MIB_TCP6ROW_OWNER_PID>(AF_INET6).into_iter().map(|r| Listener {
        port: port(r.dwLocalPort),
        pid: r.dwOwningPid,
        local: r.ucLocalAddr == std::net::Ipv6Addr::LOCALHOST.octets(),
    });
    let mut all: Vec<Listener> = four.chain(six).collect();
    // One open for everybody counts as such, though it is also open only for this computer.
    all.sort_by_key(|l| (l.port, l.pid, l.local));
    all.dedup_by_key(|l| (l.port, l.pid));
    all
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
