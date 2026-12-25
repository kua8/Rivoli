use windows::core::{w, Interface, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, SYSTEMTIME, WPARAM};
use windows::Win32::Globalization::{GetTimeFormatEx, TIME_NOSECONDS};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL};
use windows::Win32::System::LibraryLoader::{SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::Storage::EnhancedStorage::PKEY_Title;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::Shell::Common::{IObjectArray, IObjectCollection};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{DestinationList, EnumerableObjectCollection, ICustomDestinationList, IShellLinkW, ShellLink};
use windows::Win32::UI::Shell::{DefSubclassProc, FOLDERID_UserProgramFiles, SHGetKnownFolderPath, SetWindowSubclass, ShellExecuteW, KF_FLAG_DEFAULT};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetForegroundWindow, GetWindowPlacement, GetWindowRect, IsIconic, IsZoomed, MessageBoxW, SendMessageTimeoutW, SetForegroundWindow, ShowWindow, MB_ICONERROR, SMTO_ABORTIFHUNG, SW_RESTORE, SW_SHOWNORMAL, WINDOWPLACEMENT, WM_APPCOMMAND, WM_COPYDATA,
    WM_XBUTTONDBLCLK, WM_XBUTTONDOWN, WM_XBUTTONUP,
};

pub fn lock_down_libraries() {
    let _ = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
}

static ONLY: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

// Tells a page apart from anything else another program might send.
const PAGE: usize = 0x5256_4c50;

pub fn first_copy(page: Option<&str>) -> bool {
    unsafe {
        let made = CreateMutexW(None, false, w!("Local\\RivoliApp"));
        let taken = GetLastError() == ERROR_ALREADY_EXISTS;
        if made.is_err() || !taken {
            ONLY.store(made.map_or(0, |h| h.0 as isize), std::sync::atomic::Ordering::Relaxed);
            return true;
        }
        if let Ok(window) = FindWindowW(PCWSTR::null(), w!("Rivoli")) {
            let _ = ShowWindow(window, SW_RESTORE);
            let _ = SetForegroundWindow(window);
            if let Some(page) = page {
                let note = COPYDATASTRUCT { dwData: PAGE, cbData: page.len() as u32, lpData: page.as_ptr() as _ };
                SendMessageTimeoutW(window, WM_COPYDATA, WPARAM(0), LPARAM(&raw const note as isize), SMTO_ABORTIFHUNG, 3000, None);
            }
        }
        false
    }
}

// Lets the next Rivoli start while this one is still closing.
pub fn step_aside() {
    let h = ONLY.swap(0, std::sync::atomic::Ordering::Relaxed);
    if h != 0 {
        let _ = unsafe { CloseHandle(HANDLE(h as _)) };
    }
}

// Where the setup puts Rivoli.
pub fn is_home(dir: &std::path::Path) -> bool {
    let apps = unsafe {
        let Ok(p) = SHGetKnownFolderPath(&FOLDERID_UserProgramFiles, KF_FLAG_DEFAULT, None) else { return false };
        let apps = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        std::path::PathBuf::from(apps).join("Rivoli")
    };
    let real = |p: &std::path::Path| std::fs::canonicalize(p).ok();
    dir.join("Uninstall.exe").is_file() && real(dir).is_some_and(|d| real(&apps) == Some(d))
}

pub fn open_page(link: &str) -> bool {
    link.starts_with(crate::update::PAGE) && start(link)
}

pub fn round_corners(hwnd: isize) {
    let round = DWMWCP_ROUND;
    let _ = unsafe { DwmSetWindowAttribute(HWND(hwnd as _), DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const round).cast(), size_of_val(&round) as u32) };
}

pub enum Go {
    Turn(bool),
    Page(String),
}

type Turn = Box<dyn Fn(Go)>;

// The side buttons of a mouse, and the back and forward keys some keyboards have.
unsafe extern "system" fn sides(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, _: usize, turn: usize) -> LRESULT {
    if m == WM_COPYDATA {
        let note = &*(lp.0 as *const COPYDATASTRUCT);
        if note.dwData == PAGE && (1..32).contains(&note.cbData) && !note.lpData.is_null() {
            let text = std::slice::from_raw_parts(note.lpData as *const u8, note.cbData as usize);
            if let Ok(page) = std::str::from_utf8(text) {
                (*(turn as *const Turn))(Go::Page(page.into()));
                return LRESULT(1);
            }
        }
    }
    let which = match m {
        WM_XBUTTONUP => (wp.0 >> 16) & 3,
        WM_APPCOMMAND => (lp.0 >> 16) as usize & 0xfff,
        WM_XBUTTONDOWN | WM_XBUTTONDBLCLK => return LRESULT(1),
        _ => 0,
    };
    if matches!(which, 1 | 2) {
        (*(turn as *const Turn))(Go::Turn(which == 2));
        return LRESULT(1);
    }
    DefSubclassProc(h, m, wp, lp)
}

pub fn on_sides(hwnd: isize, turn: impl Fn(Go) + 'static) {
    let turn: Turn = Box::new(turn);
    let _ = unsafe { SetWindowSubclass(HWND(hwnd as _), Some(sides), 1, Box::into_raw(Box::new(turn)) as usize) };
}

// What a right-click on the taskbar button offers. An empty list takes the menu away.
pub fn menu(items: &[(String, &str)]) -> windows::core::Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let list: ICustomDestinationList = CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)?;
        if items.is_empty() {
            return list.DeleteList(PCWSTR::null());
        }
        let me = HSTRING::from(std::env::current_exe().unwrap_or_default().as_path());
        let all: IObjectCollection = CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
        for (name, page) in items {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&me)?;
            link.SetArguments(&HSTRING::from(format!("{} {page}", crate::GOTO)))?;
            link.SetIconLocation(&me, 0)?;
            let about: IPropertyStore = link.cast()?;
            about.SetValue(&PKEY_Title, &PROPVARIANT::from(name.as_str()))?;
            about.Commit()?;
            all.AddObject(&link)?;
        }
        let mut room = 0;
        let _gone: IObjectArray = list.BeginList(&mut room)?;
        list.AddUserTasks(&all)?;
        list.CommitList()
    }
}

// Where the window is when it isn't filling the screen.
pub fn frame(hwnd: isize) -> Option<[i32; 4]> {
    let window = HWND(hwnd as _);
    let mut r = RECT::default();
    unsafe {
        if !IsIconic(window).as_bool() && !IsZoomed(window).as_bool() {
            GetWindowRect(window, &mut r).ok()?;
        } else {
            let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            GetWindowPlacement(window, &mut p).ok()?;
            let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut m).ok().ok()?;
            // Windows counts this one from where a bar at the top or left ends.
            let (x, y) = (m.rcWork.left - m.rcMonitor.left, m.rcWork.top - m.rcMonitor.top);
            r = p.rcNormalPosition;
            r = RECT { left: r.left + x, top: r.top + y, right: r.right + x, bottom: r.bottom + y };
        }
    }
    Some([r.left, r.top, r.right - r.left, r.bottom - r.top])
}

pub fn on_a_screen(x: i32, y: i32) -> bool {
    !unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL) }.is_invalid()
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

pub fn fatal(message: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(message), w!("Rivoli"), MB_ICONERROR) };
}
