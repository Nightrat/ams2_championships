//! When the running AMS2 was started — what decides whether it has read a Custom AI file, since
//! the game reads those only at launch. The shared memory does not say, so the process is asked.

use std::time::SystemTime;

/// The game's executables: the plain build and the AVX one, whichever Steam launched.
#[cfg(windows)]
const GAME_EXES: [&str; 2] = ["AMS2.exe", "AMS2AVX.exe"];

/// When the running AMS2 started, or `None` when it is not running or cannot be asked.
pub fn game_started() -> Option<SystemTime> {
    #[cfg(windows)]
    return started(&GAME_EXES);
    #[cfg(not(windows))]
    None
}

/// The latest start among the running processes with one of these executable names. The latest,
/// so that a dying instance beside a fresh one cannot make the fresh one look out of date.
#[cfg(windows)]
fn started(exes: &[&str]) -> Option<SystemTime> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let mut latest = None;
    // SAFETY: FFI with a zeroed plain-data struct that carries its own size; the snapshot handle
    // is checked and closed.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry);
        while more != 0 {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
            if exes.iter().any(|e| e.eq_ignore_ascii_case(&name)) {
                latest = latest.max(creation_time(entry.th32ProcessID));
            }
            more = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
    }
    latest
}

#[cfg(windows)]
fn creation_time(pid: u32) -> Option<SystemTime> {
    use std::time::{Duration, UNIX_EPOCH};
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    /// 1601-01-01 (FILETIME's zero) to 1970-01-01, in FILETIME's 100 ns ticks.
    const TICKS_TO_UNIX: u64 = 116_444_736_000_000_000;

    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: FFI writing to four live locals; the process handle is checked and closed.
    let ok = unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process == 0 {
            return None;
        }
        let ok = GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user);
        CloseHandle(process);
        ok
    };
    if ok == 0 {
        return None;
    }
    let ticks = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
    let since = ticks.checked_sub(TICKS_TO_UNIX)?;
    Some(UNIX_EPOCH + Duration::new(since / 10_000_000, (since % 10_000_000) as u32 * 100))
}

#[cfg(all(test, windows))]
#[path = "../tests/game/process.rs"]
mod tests;
