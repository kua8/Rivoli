use std::ffi::c_void;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::UI::WindowsAndMessaging::*;

pub type R<T> = Result<T, String>;

// Marks an error in Windows' own words. People get a plain sentence, the log gets this.
const RAW: char = '\u{1}';

pub fn odd(what: &str, e: impl std::fmt::Display) -> String {
    format!("{RAW}{what}: {e}")
}

pub fn wes(what: &str) -> impl FnOnce(windows::core::Error) -> String + '_ {
    move |e| odd(what, format!("{} ({:08X})", e.message(), e.code().0))
}

pub fn code(what: &str, c: WIN32_ERROR) -> R<()> {
    if c == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(wes(what)(windows::core::Error::from_hresult(c.to_hresult())))
    }
}

pub fn is_raw(e: &str) -> bool {
    e.contains(RAW)
}

pub fn plain(e: &str) -> String {
    let Some((before, raw)) = e.split_once(RAW) else { return e.into() };
    let has = |codes: &[&str]| codes.iter().any(|c| raw.contains(&format!("({c})")));
    let said = if has(&["80070005", "80070522", "800702E4"]) {
        "Windows didn't allow it."
    } else if has(&["80070002", "80070003", "80070490", "8007048F", "80070015", "80070057", "80070459"]) {
        "Windows couldn't find it or didn't take that value."
    } else if has(&["800705B4", "80070079", "80010105", "80070102", "8001011F"]) {
        "Windows took too long to answer."
    } else if has(&["80070020", "80070021", "800700AA"]) {
        "Something else is using it right now."
    } else if has(&["80072EE2", "80072EE7", "80072EFD", "80072EFE", "8024402C", "80240438", "80072F8F"]) {
        "The internet connection didn't work."
    } else if has(&["80070032", "80004001", "80070078", "80040154", "80004002"]) {
        "This Windows version doesn't let other apps do that."
    } else {
        "Windows had a problem with it."
    };
    format!("{before}{said}")
}

pub fn num(s: &str) -> R<u32> {
    s.parse().map_err(|e| odd(s, e))
}

pub fn wide(b: &[u16]) -> String {
    let end = b.iter().position(|c| *c == 0).unwrap_or(b.len());
    String::from_utf16_lossy(&b[..end])
}

pub fn system_file(name: &str) -> String {
    let mut b = [0u16; 260];
    unsafe { GetSystemDirectoryW(Some(&mut b)) };
    format!(r"{}\{name}", wide(&b))
}

pub fn on_off(on: bool) -> String {
    if on { "on" } else { "off" }.into()
}

pub struct Key(pub HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

pub fn open(path: &str, sam: REG_SAM_FLAGS) -> R<Key> {
    let mut k = HKEY::default();
    code("RegOpenKeyEx", unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(path), None, sam, &mut k) })?;
    Ok(Key(k))
}

pub fn reg_dword(path: &str, name: &str) -> R<Option<u32>> {
    let k = open(path, KEY_READ)?;
    let (mut v, mut len, mut ty) = (0u32, 4u32, REG_VALUE_TYPE::default());
    let c = unsafe { RegQueryValueExW(k.0, &HSTRING::from(name), None, Some(&mut ty), Some((&raw mut v).cast()), Some(&mut len)) };
    if c == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    code("RegQueryValueEx", c)?;
    if ty == REG_DWORD {
        Ok(Some(v))
    } else {
        Err(odd(name, format!("unexpected registry type {}", ty.0)))
    }
}

pub fn make(path: &str) -> R<Key> {
    let mut k = HKEY::default();
    code("RegCreateKeyEx", unsafe { RegCreateKeyExW(HKEY_CURRENT_USER, &HSTRING::from(path), None, None, REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, None, &mut k, None) })?;
    Ok(Key(k))
}

pub fn reg_dword_or(path: &str, name: &str, or: u32) -> R<u32> {
    match open(path, KEY_READ) {
        Ok(_) => Ok(reg_dword(path, name)?.unwrap_or(or)),
        Err(_) => Ok(or),
    }
}

pub fn reg_bytes(root: HKEY, path: &str, name: &str) -> Option<Vec<u8>> {
    let (path, name) = (HSTRING::from(path), HSTRING::from(name));
    let mut len = 0;
    unsafe {
        RegGetValueW(root, &path, &name, RRF_RT_ANY | RRF_NOEXPAND, None, None, Some(&mut len)).ok().ok()?;
        let mut out = vec![0u8; len as usize];
        RegGetValueW(root, &path, &name, RRF_RT_ANY | RRF_NOEXPAND, None, Some(out.as_mut_ptr().cast()), Some(&mut len)).ok().ok()?;
        out.truncate(len as usize);
        Some(out)
    }
}

pub fn reg_text(root: HKEY, path: &str, name: &str) -> Option<String> {
    let b = reg_bytes(root, path, name)?;
    let w: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    Some(wide(&w))
}

pub fn reg_set(path: &str, name: &str, kind: REG_VALUE_TYPE, bytes: &[u8]) -> R<()> {
    let k = make(path)?;
    code("RegSetValueEx", unsafe { RegSetValueExW(k.0, &HSTRING::from(name), None, kind, Some(bytes)) })
}

pub fn reg_set_text(path: &str, name: &str, v: &str) -> R<()> {
    let b: Vec<u8> = v.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    reg_set(path, name, REG_SZ, &b)
}

pub fn reg_names(root: HKEY, path: &str, keys: bool) -> Vec<String> {
    let mut k = HKEY::default();
    let mut out = vec![];
    unsafe {
        if RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut k).is_err() {
            return out;
        }
        let k = Key(k);
        for i in 0.. {
            let mut b = [0u16; 1024];
            let mut n = b.len() as u32;
            let to = Some(windows::core::PWSTR(b.as_mut_ptr()));
            let c = if keys { RegEnumKeyExW(k.0, i, to, &mut n, None, None, None, None) } else { RegEnumValueW(k.0, i, to, &mut n, None, None, None, None) };
            if c.is_err() {
                break;
            }
            out.push(wide(&b[..n as usize]));
        }
    }
    out
}

pub fn reg_set_dword(path: &str, name: &str, v: u32) -> R<()> {
    let k = make(path)?;
    code("RegSetValueEx", unsafe { RegSetValueExW(k.0, &HSTRING::from(name), None, REG_DWORD, Some(&v.to_le_bytes())) })
}

pub fn broadcast(area: &str) {
    let s = HSTRING::from(area);
    unsafe {
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(PCWSTR(s.as_ptr()).0 as isize), SMTO_ABORTIFHUNG, 200, None);
    }
}

pub fn spi_get<T: Default>(action: SYSTEM_PARAMETERS_INFO_ACTION) -> R<T> {
    let mut v = T::default();
    unsafe { SystemParametersInfoW(action, 0, Some((&raw mut v).cast()), Default::default()) }.map_err(wes("SystemParametersInfo"))?;
    Ok(v)
}

pub fn spi_set(action: SYSTEM_PARAMETERS_INFO_ACTION, ui: u32, pv: Option<*mut c_void>) -> R<()> {
    unsafe { SystemParametersInfoW(action, ui, pv, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE) }.map_err(wes("SystemParametersInfo"))
}

pub fn expand(s: &str) -> String {
    let mut b = [0u16; 1024];
    unsafe { windows::Win32::System::Environment::ExpandEnvironmentStringsW(&windows::core::HSTRING::from(s), Some(&mut b)) };
    wide(&b)
}
