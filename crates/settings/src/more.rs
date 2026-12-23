use crate::win::*;
use crate::{kind, on_off_text, one, slow, switch, Control, Kind};
use std::ffi::c_void;
use windows::core::{interface, IUnknown, IUnknown_Vtbl, GUID, HRESULT, HSTRING};
use windows::Foundation::Uri;
use windows::Networking::Connectivity::NetworkInformation;
use windows::Networking::NetworkOperators::{NetworkOperatorTetheringManager, TetheringOperationStatus, TetheringOperationalState};
use windows::Storage::StorageFile;
use windows::System::UserProfile::LockScreen;
use windows::Win32::Networking::WinInet::{InternetSetOptionW, INTERNET_OPTION_REFRESH, INTERNET_OPTION_SETTINGS_CHANGED};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::WindowsAndMessaging::SYSTEM_PARAMETERS_INFO_ACTION;

const ACCESSIBILITY: &str = r"Software\Microsoft\Accessibility";
const CURSORS: &str = r"Control Panel\Cursors";
const VIDEO: &str = r"Software\Microsoft\Windows\CurrentVersion\VideoSettings";
const USB: &str = r"Software\Microsoft\Shell\USB";
const CONTENT: &str = r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager";
pub const INTERNET: &str = r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";
pub const KEYS: [&str; 5] = [ACCESSIBILITY, CURSORS, VIDEO, USB, INTERNET];

// Not in any header: it's what Windows' own pointer slider calls.
const SPI_SETCURSORSIZE: SYSTEM_PARAMETERS_INFO_ACTION = SYSTEM_PARAMETERS_INFO_ACTION(0x2029);
const RADIOS: GUID = GUID::from_u128(0x581333f6_28db_41be_bc7a_ff201f12f3f6);

#[interface("db3afbfb-08e6-46c6-aa70-bf9a34c30ab7")]
unsafe trait IRadioManager: IUnknown {
    fn is_supported(&self, yes: *mut u32) -> HRESULT;
    fn radios(&self, all: *mut *mut c_void) -> HRESULT;
    fn state(&self, on: *mut i32, a: *mut i32, b: *mut i32) -> HRESULT;
    fn set_state(&self, on: i32) -> HRESULT;
}

fn radio_manager() -> R<IRadioManager> {
    unsafe { CoCreateInstance(&RADIOS, None, CLSCTX_ALL) }.map_err(wes("airplane mode"))
}

fn airplane() -> R<bool> {
    let (mut on, mut a, mut b) = (0, 0, 0);
    unsafe { radio_manager()?.state(&mut on, &mut a, &mut b) }.ok().map_err(wes("airplane mode"))?;
    Ok(on == 0)
}

fn hotspot() -> R<Option<NetworkOperatorTetheringManager>> {
    let Ok(profile) = NetworkInformation::GetInternetConnectionProfile() else { return Ok(None) };
    Ok(NetworkOperatorTetheringManager::CreateFromConnectionProfile(&profile).ok())
}

fn hotspot_write(on: bool) -> R<()> {
    let m = hotspot()?.ok_or("There's no connection to share.")?;
    let job = if on { m.StartTetheringAsync() } else { m.StopTetheringAsync() };
    let done = job.and_then(|j| j.join()).map_err(wes("hotspot"))?;
    if done.Status() == Ok(TetheringOperationStatus::Success) {
        return Ok(());
    }
    let why = done.AdditionalErrorMessage().map(|m| m.to_string()).unwrap_or_default();
    Err(if why.is_empty() { "Windows couldn't switch the hotspot.".into() } else { why })
}

fn lock_read() -> R<String> {
    if reg_dword_or(CONTENT, "RotatingLockScreenEnabled", 0)? == 1 {
        return Ok(String::new());
    }
    let path = LockScreen::OriginalImageFile().and_then(|u| Uri::UnescapeComponent(&u.Path()?));
    Ok(path.map(|p| p.to_string().trim_start_matches('/').replace('/', "\\")).unwrap_or_default())
}

fn lock_write(v: &str) -> R<()> {
    if v.is_empty() {
        return Err("Rivoli can't turn Windows spotlight back on. That's on the Windows page.".into());
    }
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(v)).and_then(|f| f.join()).map_err(wes("lock screen"))?;
    LockScreen::SetImageFileAsync(&file).and_then(|j| j.join()).map_err(wes("lock screen"))
}

pub fn internet_changed() {
    unsafe {
        let _ = InternetSetOptionW(None, INTERNET_OPTION_SETTINGS_CHANGED, None, 0);
        let _ = InternetSetOptionW(None, INTERNET_OPTION_REFRESH, None, 0);
    }
}

macro_rules! plain {
    ($id:literal, $name:literal, $words:literal, $link:literal, $path:expr, $value:literal, $default:literal) => {
        kind!($id, $name, $words, $link, || one(on_off(reg_dword_or($path, $value, $default)? != 0)), |_, v| reg_set_dword($path, $value, (v == "on") as u32), on_off_text, switch)
    };
}

pub const KINDS: &[Kind] = &[
    slow(kind!(
        "airplane",
        "Airplane mode",
        "flight wireless off radios",
        "ms-settings:network-airplanemode",
        || one(on_off(airplane()?)),
        |_, v| unsafe { radio_manager()?.set_state((v != "on") as i32) }.ok().map_err(wes("airplane mode")),
        on_off_text,
        switch
    )),
    slow(kind!(
        "hotspot",
        "Mobile hotspot",
        "share internet tether wifi",
        "ms-settings:network-mobilehotspot",
        || match hotspot()? {
            Some(m) => one(on_off(m.TetheringOperationalState() == Ok(TetheringOperationalState::On))),
            None => Ok(vec![]),
        },
        |_, v| hotspot_write(v == "on"),
        on_off_text,
        switch
    )),
    kind!(
        "proxy",
        "Use the proxy",
        "server network",
        "ms-settings:network-proxy",
        || match reg_text(HKEY_CURRENT_USER, INTERNET, "ProxyServer").filter(|s| !s.is_empty()) {
            Some(_) => one(on_off(reg_dword_or(INTERNET, "ProxyEnable", 0)? != 0)),
            None => Ok(vec![]),
        },
        |_, v| {
            reg_set_dword(INTERNET, "ProxyEnable", (v == "on") as u32)?;
            internet_changed();
            Ok(())
        },
        on_off_text,
        switch
    ),
    kind!(
        "text_size",
        "Text size",
        "bigger font larger letters",
        "ms-settings:easeofaccess-display",
        || one(reg_dword_or(ACCESSIBILITY, "TextScaleFactor", 100)?.to_string()),
        |_, v| {
            reg_set_dword(ACCESSIBILITY, "TextScaleFactor", num(v)?.clamp(100, 225))?;
            broadcast("WindowMetrics");
            Ok(())
        },
        crate::percent,
        crate::slide::<100, 225>
    ),
    kind!(
        "pointer_size",
        "Pointer size",
        "cursor big mouse larger",
        "ms-settings:easeofaccess-mousepointer",
        || one((reg_dword_or(CURSORS, "CursorBaseSize", 32)?.clamp(32, 256) / 16 - 1).to_string()),
        |_, v| spi_set(SPI_SETCURSORSIZE, 0, Some(((num(v)?.clamp(1, 15) + 1) * 16) as usize as *mut c_void)),
        |v| v.into(),
        crate::slide::<1, 15>
    ),
    slow(kind!(
        "lock_picture",
        "Lock screen picture",
        "sign in background image",
        "ms-settings:lockscreen",
        || one(lock_read()?),
        |_, v| lock_write(v),
        |v| std::path::Path::new(v).file_name().map_or("Windows spotlight".into(), |n| n.to_string_lossy().into()),
        |_, _| Control::Picture
    )),
    plain!("video_hdr", "HDR for videos", "movies streaming netflix", "ms-settings:videoplayback", VIDEO, "EnableHDRForPlayback", 0),
    plain!("video_better", "Enhance videos", "movies processing quality", "ms-settings:videoplayback", VIDEO, "EnableAutoEnhanceDuringPlayback", 0),
    plain!("usb_errors", "Warn about USB problems", "port cable notification", "ms-settings:usb", USB, "NotifyOnUsbErrors", 1),
    plain!("usb_weak", "Warn about slow charging", "usb charger weak notification", "ms-settings:usb", USB, "NotifyOnWeakCharger", 1),
];
