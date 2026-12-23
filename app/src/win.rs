use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, FILETIME, HWND, SYSTEMTIME};
use windows::Win32::Globalization::{GetTimeFormatEx, TIME_NOSECONDS};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
use windows::Win32::System::LibraryLoader::{SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, GetProcessTimes};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetForegroundWindow, MessageBoxW, SetForegroundWindow, ShowWindow, MB_ICONERROR, SW_RESTORE, SW_SHOWNORMAL};

pub fn lock_down_libraries() {
    let _ = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
}

pub fn first_copy() -> bool {
    unsafe {
        let made = CreateMutexW(None, false, w!("Local\\RivoliApp"));
        if made.is_err() || GetLastError() != ERROR_ALREADY_EXISTS {
            return true;
        }
        if let Ok(window) = FindWindowW(PCWSTR::null(), w!("Rivoli")) {
            let _ = ShowWindow(window, SW_RESTORE);
            let _ = SetForegroundWindow(window);
        }
        false
    }
}

pub fn round_corners(hwnd: isize) {
    let round = DWMWCP_ROUND;
    let _ = unsafe { DwmSetWindowAttribute(HWND(hwnd as _), DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const round).cast(), size_of_val(&round) as u32) };
}

pub const TOOLS: [&str; 8] = ["magnify.exe", "narrator.exe", "osk.exe", "DisplaySwitch.exe", "LiveCaptions.exe", "VoiceAccess.exe", "netplwiz.exe", "rasphone.exe"];

pub fn run(file: &str) -> bool {
    TOOLS.contains(&file) && start(file)
}

fn start(what: &str) -> bool {
    let code = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(what), None, None, SW_SHOWNORMAL) };
    code.0 as usize > 32
}

pub fn open_folder(path: &std::path::Path) -> bool {
    path.is_dir() && unsafe { ShellExecuteW(None, w!("explore"), &HSTRING::from(path.as_os_str()), None, None, SW_SHOWNORMAL) }.0 as usize > 32
}

pub fn in_front(hwnd: isize) -> bool {
    unsafe { GetForegroundWindow() }.0 as isize == hwnd
}

pub fn open(link: &str) -> bool {
    if !link.strip_prefix("ms-settings:").is_some_and(|p| p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')) {
        return false;
    }
    start(link)
}

pub fn clock(hour: u32, minute: u32) -> String {
    let t = SYSTEMTIME { wYear: 2026, wMonth: 1, wDay: 1, wHour: hour as u16, wMinute: minute as u16, ..Default::default() };
    let mut out = [0u16; 32];
    let n = unsafe { GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&t), None, Some(&mut out)) };
    if n > 1 {
        String::from_utf16_lossy(&out[..n as usize - 1])
    } else {
        format!("{hour}:{minute:02}")
    }
}

pub fn since_start() -> Option<u128> {
    let (mut born, mut a, mut b, mut c) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut born, &mut a, &mut b, &mut c) }.ok()?;
    let ticks = ((born.dwHighDateTime as u64) << 32) | born.dwLowDateTime as u64;
    let unix = std::time::Duration::from_nanos(ticks.checked_sub(116_444_736_000_000_000)? * 100);
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH + unix).ok().map(|d| d.as_millis())
}

pub fn fatal(message: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(message), w!("Rivoli"), MB_ICONERROR) };
}
