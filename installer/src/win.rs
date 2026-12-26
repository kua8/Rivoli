use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows::core::{w, Interface, Result, BOOL, GUID, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::ProcessStatus::K32EnumProcesses;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn lock_down_libraries() {
    let _ = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
}

pub fn start_thread() {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
}

pub fn first_copy() -> bool {
    unsafe {
        let made = CreateMutexW(None, false, w!("Local\\RivoliSetup"));
        if made.is_err() || GetLastError() != ERROR_ALREADY_EXISTS {
            return true;
        }
        if let Ok(window) = FindWindowW(PCWSTR::null(), w!("Rivoli Setup")) {
            let _ = ShowWindow(window, SW_RESTORE);
            let _ = SetForegroundWindow(window);
        }
        false
    }
}

pub fn dress(hwnd: isize) {
    let round = DWMWCP_ROUND;
    let _ = unsafe { DwmSetWindowAttribute(HWND(hwnd as _), DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const round).cast(), size_of_val(&round) as u32) };
}

pub fn motion() -> bool {
    let mut on = BOOL(1);
    let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), Default::default()) };
    on.as_bool()
}

pub fn fatal(message: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(message), w!("Rivoli Setup"), MB_ICONERROR) };
}

pub fn part(name: PCWSTR) -> Option<&'static [u8]> {
    unsafe {
        let found = FindResourceW(None, name, PCWSTR(10 as _));
        if found.is_invalid() {
            return None;
        }
        let size = SizeofResource(None, found) as usize;
        let at = LockResource(LoadResource(None, found).ok()?) as *const u8;
        (!at.is_null()).then(|| std::slice::from_raw_parts(at, size))
    }
}

pub fn folder(id: &GUID) -> Result<PathBuf> {
    unsafe {
        // The folder for apps is not there yet on a new Windows.
        let text = SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None)?;
        let path = text.to_string();
        CoTaskMemFree(Some(text.0.cast()));
        Ok(path?.into())
    }
}

pub fn today() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{:04}{:02}{:02}", t.wYear, t.wMonth, t.wDay)
}

pub fn same(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
}

fn program_of(pid: u32) -> Option<PathBuf> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut text, mut n) = ([0u16; 1024], 1024);
        let done = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(text.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        done.ok()?;
        Some(String::from_utf16_lossy(&text[..n as usize]).into())
    }
}

fn running(app: &Path) -> Vec<u32> {
    let mut all = vec![0u32; 4096];
    let mut bytes = 0;
    let _ = unsafe { K32EnumProcesses(all.as_mut_ptr(), size_of_val(&all[..]) as u32, &mut bytes) };
    all.truncate(bytes as usize / 4);
    all.retain(|pid| program_of(*pid).is_some_and(|p| same(&p, app)));
    all
}

pub fn is_open(app: &Path) -> bool {
    !running(app).is_empty()
}

// Asks nicely and waits, so Rivoli gets to save. Never ends it by force.
pub fn close(app: &Path) -> bool {
    unsafe extern "system" fn ask(window: HWND, pids: LPARAM) -> BOOL {
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(window, Some(&mut pid));
            let mut title = [0u16; 16];
            let n = GetWindowTextW(window, &mut title) as usize;
            // By title, because closing the hidden window that carries its events would freeze it.
            if String::from_utf16_lossy(&title[..n]) == "Rivoli" && (*(pids.0 as *const Vec<u32>)).contains(&pid) {
                let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        true.into()
    }
    let pids = running(app);
    if pids.is_empty() {
        return true;
    }
    let _ = unsafe { EnumWindows(Some(ask), LPARAM(&raw const pids as isize)) };
    let end = Instant::now() + Duration::from_secs(12);
    while Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
        if running(app).is_empty() {
            return true;
        }
    }
    false
}

pub fn make_link(at: &Path, app: &Path) -> Result<()> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(app))?;
        link.SetWorkingDirectory(&HSTRING::from(app.parent().unwrap_or(app)))?;
        link.SetDescription(w!("Windows Settings, rebuilt to be quick"))?;
        link.SetIconLocation(&HSTRING::from(app), 0)?;
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(at), true)?;
        SHChangeNotify(SHCNE_CREATE, SHCNF_PATHW, Some(HSTRING::from(at).as_ptr().cast()), None);
    }
    Ok(())
}

pub fn link_goes_to(at: &Path, app: &Path) -> bool {
    let read = || unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.cast::<IPersistFile>()?.Load(&HSTRING::from(at), STGM_READ)?;
        let mut text = [0u16; 1024];
        link.GetPath(&mut text, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)?;
        Result::Ok(PathBuf::from(String::from_utf16_lossy(text.split(|c| *c == 0).next().unwrap_or(&[]))))
    };
    at.is_file() && read().is_ok_and(|p| same(&p, app))
}

pub fn refresh(gone: &Path) {
    unsafe {
        SHChangeNotify(SHCNE_DELETE, SHCNF_PATHW, Some(HSTRING::from(gone).as_ptr().cast()), None);
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
}

pub fn set_text(key: &str, name: &str, value: &str) -> Result<()> {
    let wide: Vec<u16> = value.encode_utf16().chain([0]).collect();
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_SZ.0, Some(wide.as_ptr().cast()), wide.len() as u32 * 2) }.ok()
}

pub fn set_number(key: &str, name: &str, value: u32) -> Result<()> {
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_DWORD.0, Some((&raw const value).cast()), 4) }.ok()
}

pub fn text(key: &str, name: &str) -> Option<String> {
    let mut out = [0u16; 512];
    let mut n = size_of_val(&out) as u32;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(out.as_mut_ptr().cast()), Some(&mut n)) }.ok().ok()?;
    Some(String::from_utf16_lossy(out[..n as usize / 2].split(|c| *c == 0).next().unwrap_or(&[])))
}

pub fn drop_key(key: &str) -> Result<()> {
    match unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key)) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        other => other.ok(),
    }
}
