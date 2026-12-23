use crate::things::{size, start, Act, Thing};
use crate::win::*;
use crate::{kind, on_off_text, one, slow, switch, Control, Kind};
use std::ffi::c_void;
use std::time::{Duration, Instant};
use windows::core::{GUID, HSTRING, PCWSTR, PWSTR};
use windows::Foundation::DateTime;
use windows::Networking::Connectivity::{DataUsageGranularity, NetworkInformation, NetworkUsageStates, TriStates};
use windows::Win32::Foundation::WIN32_ERROR;
use windows::Win32::System::Power::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{AssocQueryStringW, ASSOCF_NONE, ASSOCSTR_FRIENDLYAPPNAME};
use windows::Win32::UI::WindowsAndMessaging::*;

const FILTER: &str = r"Software\Microsoft\ColorFiltering";
const LOGON: &str = r"Software\Microsoft\Windows NT\CurrentVersion\Winlogon";
const CURSORS: &str = r"Control Panel\Cursors";
const SCHEMES: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Control Panel\Cursors\Schemes";
const USUAL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Control Panel\Cursors\Default";
const OWN_SCHEMES: &str = r"Control Panel\Cursors\Schemes";
pub const AUDIO: &str = r"Software\Microsoft\Multimedia\Audio";
pub const KEYS: [&str; 3] = [FILTER, LOGON, AUDIO];
const FILTERS: [(&str, &str); 7] =
    [("off", "Off"), ("0", "Gray"), ("2", "Gray, inverted"), ("1", "Inverted"), ("3", "Red-green, green weak"), ("4", "Red-green, red weak"), ("5", "Blue-yellow")];
const POINTERS: [(&str, &str); 3] = [("Windows Aero", "White"), ("Windows Black", "Black"), ("Windows Inverted", "Inverted")];
const SLOTS: [&str; 17] =
    ["Arrow", "Help", "AppStarting", "Wait", "Crosshair", "IBeam", "NWPen", "No", "SizeNS", "SizeWE", "SizeNWSE", "SizeNESW", "SizeAll", "UpArrow", "Hand", "Pin", "Person"];

fn filter_on() -> R<bool> {
    Ok(reg_dword_or(FILTER, "Active", 0)? == 1)
}

// Only Windows itself may switch the filter, so this presses its own shortcut, Windows+Ctrl+C.
fn press() -> R<()> {
    let key = |k: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: k, dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, ..Default::default() } },
    };
    let all = [key(VK_LWIN, false), key(VK_CONTROL, false), key(VK_C, false), key(VK_C, true), key(VK_CONTROL, true), key(VK_LWIN, true)];
    let n = unsafe { SendInput(&all, size_of::<INPUT>() as i32) };
    if n as usize == all.len() {
        Ok(())
    } else {
        Err("Windows didn't take the shortcut.".into())
    }
}

fn turn_filter(on: bool) -> R<()> {
    if filter_on()? == on {
        return Ok(());
    }
    press()?;
    let end = Instant::now() + Duration::from_secs(3);
    while Instant::now() < end {
        std::thread::sleep(Duration::from_millis(60));
        if filter_on()? == on {
            return Ok(());
        }
    }
    Err("Windows didn't switch the filter.".into())
}

fn filter_write(v: &str) -> R<()> {
    let hot = reg_dword_or(FILTER, "HotkeyEnabled", 0)?;
    reg_set_dword(FILTER, "HotkeyEnabled", 1)?;
    std::thread::sleep(Duration::from_millis(250));
    let done = (|| {
        turn_filter(false)?;
        if v != "off" {
            reg_set_dword(FILTER, "FilterType", num(v)?.min(5))?;
            turn_filter(true)?;
        }
        Ok(())
    })();
    reg_set_dword(FILTER, "HotkeyEnabled", hot)?;
    done
}

fn named(all: &[(&str, &str)], v: &str) -> String {
    all.iter().find(|o| o.0 == v).map_or(v, |o| o.1).into()
}

fn scheme(name: &str) -> Option<String> {
    reg_text(HKEY_CURRENT_USER, OWN_SCHEMES, name).or_else(|| reg_text(HKEY_LOCAL_MACHINE, SCHEMES, name))
}

fn pointers(now: &str) -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> = POINTERS.iter().filter(|p| scheme(p.0).is_some()).map(|p| (p.0.into(), p.1.into())).collect();
    all.extend(reg_names(HKEY_CURRENT_USER, OWN_SCHEMES, false).into_iter().map(|n| (n.clone(), n)));
    if !all.iter().any(|a| a.0 == now) {
        all.insert(0, (now.into(), show_pointer(now)));
    }
    all
}

fn show_pointer(v: &str) -> String {
    if v.is_empty() {
        "Windows default".into()
    } else {
        named(&POINTERS, v)
    }
}

fn pointer_write(v: &str) -> R<()> {
    let usual = v.is_empty() || v == "Windows Default";
    let files = if usual { String::new() } else { scheme(v).ok_or("That pointer set has no saved files to go back to.")? };
    let files: Vec<&str> = files.split(',').collect();
    for (i, slot) in SLOTS.iter().enumerate() {
        let file = if usual { reg_text(HKEY_LOCAL_MACHINE, USUAL, slot).unwrap_or_default() } else { files.get(i).copied().unwrap_or_default().into() };
        let b: Vec<u8> = file.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        reg_set(CURSORS, slot, REG_EXPAND_SZ, &b)?;
    }
    reg_set_text(CURSORS, "", v)?;
    unsafe { SystemParametersInfoW(SPI_SETCURSORS, 0, None, SPIF_SENDCHANGE) }.map_err(wes("pointer"))
}

const NO_GROUP: GUID = GUID::from_u128(0xfea3413e_7e05_4911_9a71_700331f1c294);
const ASK_AFTER_SLEEP: GUID = GUID::from_u128(0x0e796bdb_100d_47d6_a2d5_f7d2daa51f51);

pub fn asks_after_sleep() -> R<bool> {
    let (s, mut v) = (crate::power::scheme()?, 1);
    code("PowerReadACValueIndex", unsafe { PowerReadACValueIndex(None, Some(&s), Some(&NO_GROUP), Some(&ASK_AFTER_SLEEP), &mut v) })?;
    Ok(v != 0)
}

pub fn ask_after_sleep(on: bool) -> R<()> {
    let s = crate::power::scheme()?;
    unsafe {
        code("PowerWriteACValueIndex", PowerWriteACValueIndex(None, &s, Some(&NO_GROUP), Some(&ASK_AFTER_SLEEP), on as u32))?;
        code("PowerWriteDCValueIndex", WIN32_ERROR(PowerWriteDCValueIndex(None, &s, Some(&NO_GROUP), Some(&ASK_AFTER_SLEEP), on as u32)))?;
        code("PowerSetActiveScheme", PowerSetActiveScheme(None, Some(&s)))
    }
}

pub const KINDS: &[Kind] = &[
    slow(kind!(
        "filter",
        "Color filter",
        "colour blind grayscale inverted colorblind",
        "ms-settings:easeofaccess-colorfilter",
        || one(if filter_on()? { reg_dword_or(FILTER, "FilterType", 0)?.to_string() } else { "off".into() }),
        |_, v| filter_write(v),
        |v| named(&FILTERS, v),
        |_, _| Control::Pick(FILTERS.iter().map(|o| (o.0.into(), o.1.into())).collect())
    )),
    kind!(
        "mono",
        "Mono sound",
        "one ear audio both hearing",
        "ms-settings:easeofaccess-audio",
        || one(on_off(reg_dword_or(AUDIO, "AccessibilityMonoMixState", 0)? == 1)),
        |_, v| crate::audio::set_mono(v == "on"),
        on_off_text,
        |p, v| if crate::audio::mono_works() { switch(p, v) } else { Control::Open }
    ),
    kind!(
        "pointer_look",
        "Pointer color",
        "cursor mouse black white scheme colour",
        "ms-settings:easeofaccess-mousepointer",
        || one(reg_text(HKEY_CURRENT_USER, CURSORS, "").unwrap_or_default()),
        |_, v| pointer_write(v),
        show_pointer,
        |_, v| Control::Pick(pointers(v))
    ),
    kind!(
        "touch_show",
        "Show where you touch",
        "touch screen finger circle feedback",
        "ms-settings:easeofaccess-mousepointer",
        || one(on_off(spi_get::<u32>(SPI_GETCONTACTVISUALIZATION)? != 0)),
        |_, v| spi_set(SPI_SETCONTACTVISUALIZATION, 0, Some((v == "on") as usize as *mut c_void)),
        on_off_text,
        switch
    ),
    kind!(
        "restart_apps",
        "Open your apps again after a restart",
        "sign in restore save restartable",
        "ms-settings:signinoptions",
        || one(on_off(reg_dword_or(LOGON, "RestartApps", 0)? == 1)),
        |_, v| reg_set_dword(LOGON, "RestartApps", (v == "on") as u32),
        on_off_text,
        switch
    ),
    kind!(
        "dynamic_lock",
        "Lock when you walk away",
        "dynamic lock phone bluetooth",
        "ms-settings:signinoptions",
        || one(on_off(reg_dword_or(LOGON, "EnableGoodbye", 0)? == 1)),
        |_, v| reg_set_dword(LOGON, "EnableGoodbye", (v == "on") as u32),
        on_off_text,
        switch
    ),
];

pub fn people() -> R<Vec<Thing>> {
    let all = crate::admin::rows("SELECT Name, FullName, Disabled FROM Win32_UserAccount WHERE LocalAccount = TRUE", ["Name", "FullName", "Disabled"])?;
    let me = std::env::var("USERNAME").unwrap_or_default();
    let mut out: Vec<Thing> = all
        .into_iter()
        .filter(|[_, _, off]| !matches!(off.to_lowercase().as_str(), "true" | "-1" | "1"))
        .map(|[name, full, _]| {
            let mine = name.eq_ignore_ascii_case(&me);
            let note = if mine { "You" } else { "Can sign in here" };
            Thing { name: if full.is_empty() { name.clone() } else { full }, id: name, note: note.into(), act: Act::None, also: Act::None, signal: None }
        })
        .collect();
    out.sort_by_key(|t| (t.note != "You", t.name.to_lowercase()));
    Ok(out)
}

pub fn usage() -> R<Vec<Thing>> {
    let e = |e| wes("data usage")(e);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let time = |s: i64| DateTime { UniversalTime: s * 10_000_000 + 116_444_736_000_000_000 };
    let states = NetworkUsageStates { Roaming: TriStates::DoNotCare, Shared: TriStates::DoNotCare };
    let mut out: Vec<(u64, Thing)> = vec![];
    for p in NetworkInformation::GetConnectionProfiles().map_err(e)? {
        let Ok(all) = p.GetNetworkUsageAsync(time(now - 30 * 86400), time(now), DataUsageGranularity::Total, states).and_then(|j| j.join()) else { continue };
        let (mut down, mut up) = (0, 0);
        for u in all {
            down += u.BytesReceived().unwrap_or(0);
            up += u.BytesSent().unwrap_or(0);
        }
        let name = p.ProfileName().map(|n| n.to_string()).unwrap_or_default();
        if down + up > 0 && !name.is_empty() {
            out.push((down + up, Thing { id: name.clone(), name, note: format!("{} down, {} up", size(down), size(up)), act: Act::None, also: Act::None, signal: None }));
        }
    }
    out.sort_by_key(|u| std::cmp::Reverse(u.0));
    Ok(out.into_iter().map(|u| u.1).collect())
}

pub fn defaults() -> Vec<Thing> {
    let what = [("http", "Web browser"), ("mailto", "Email"), (".pdf", "PDF files"), (".jpg", "Pictures"), (".mp4", "Videos"), (".mp3", "Music"), (".txt", "Text files")];
    what.iter()
        .map(|(id, name)| {
            let (mut b, mut n) = ([0u16; 260], 260);
            let c = unsafe { AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_FRIENDLYAPPNAME, &HSTRING::from(*id), PCWSTR::null(), Some(PWSTR(b.as_mut_ptr())), &mut n) };
            let app = if c.is_ok() { wide(&b) } else { "Nothing yet".into() };
            Thing { id: id.to_string(), name: name.to_string(), note: app, act: Act::Defaults, also: Act::None, signal: None }
        })
        .collect()
}

pub fn open_defaults() -> R<()> {
    start("ms-settings:defaultapps", "")
}
