use crate::admin::rows;
use crate::things::{start, Act, Thing};
use crate::win::*;
use crate::{kind, on_off_text, one, slide, switch, Control, Kind, Spot};
use std::ffi::c_void;
use windows::core::{s, w, GUID, HSTRING};
use windows::Win32::Graphics::Printing::*;
use windows::Win32::NetworkManagement::Rras::RasDeleteEntryW;
use windows::Win32::Security::Authentication::Identity::{SLIsGenuineLocal, SL_GENUINE_STATE, SL_GEN_STATE_IS_GENUINE};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const VOICES: &str = r"SOFTWARE\Microsoft\Speech\Voices\Tokens";
const VOICE: &str = r"Software\Microsoft\Speech\Voices";
const NET: &str = r"SYSTEM\CurrentControlSet\Control\Network\{4D36E972-E325-11CE-BFC1-08002BE10318}";
pub const KEYS: [&str; 1] = [VOICE];

const GET_PAD: SYSTEM_PARAMETERS_INFO_ACTION = SYSTEM_PARAMETERS_INFO_ACTION(0xae);
const SET_PAD: SYSTEM_PARAMETERS_INFO_ACTION = SYSTEM_PARAMETERS_INFO_ACTION(0xaf);

// TOUCHPAD_PARAMETERS_V1: only whole words, with two of them holding the flags.
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Pad {
    version: u32,
    contacts: u32,
    legacy: u32,
    status: u32,
    flags: u32,
    sensitivity: u32,
    speed: u32,
    feedback: u32,
    click: u32,
    corner: [u32; 2],
}

fn pad() -> Option<Pad> {
    let mut p = Pad { version: 1, ..Default::default() };
    unsafe { SystemParametersInfoW(GET_PAD, size_of::<Pad>() as u32, Some((&raw mut p).cast()), Default::default()) }.ok()?;
    (p.status & 1 == 1).then_some(p)
}

fn pad_read(f: impl Fn(&Pad) -> String) -> R<Vec<Spot>> {
    pad().map_or(Ok(vec![]), |p| one(f(&p)))
}

fn pad_write(f: impl Fn(&mut Pad)) -> R<()> {
    let mut p = pad().ok_or("There's no touchpad here.")?;
    f(&mut p);
    spi_set(SET_PAD, size_of::<Pad>() as u32, Some((&raw mut p).cast()))
}

fn flag(p: &mut Pad, bit: u32, on: bool) {
    p.flags = p.flags & !(1 << bit) | (on as u32) << bit;
}

macro_rules! pad {
    ($id:literal, $name:literal, $words:literal, $bit:literal) => {
        kind!(
            $id,
            $name,
            $words,
            "ms-settings:devices-touchpad",
            || pad_read(|p| on_off(p.flags >> $bit & 1 == 1)),
            |_, v| pad_write(|p| flag(p, $bit, v == "on")),
            on_off_text,
            switch
        )
    };
}

const FEEL: [(&str, &str); 5] = [("0", "Most sensitive"), ("1", "High"), ("2", "Medium"), ("3", "Low"), ("4", "Least sensitive")];
const HANDS: [(&str, &str); 2] = [("0", "Left"), ("1", "Right")];

fn named(all: &[(&str, &str)], v: &str) -> String {
    all.iter().find(|o| o.0 == v).map_or(v, |o| o.1).into()
}

fn options(all: &[(&str, &str)]) -> Control {
    Control::Pick(all.iter().map(|o| (o.0.into(), o.1.into())).collect())
}

fn voices() -> Vec<(String, String)> {
    let all = reg_names(HKEY_LOCAL_MACHINE, VOICES, true);
    all.into_iter()
        .map(|t| {
            let name = reg_text(HKEY_LOCAL_MACHINE, &format!(r"{VOICES}\{t}"), "").unwrap_or_else(|| t.clone());
            let name = name.trim_start_matches("Microsoft ").replace(" Desktop - ", ", ");
            (format!(r"HKEY_LOCAL_MACHINE\{VOICES}\{t}"), name)
        })
        .collect()
}

pub const KINDS: &[Kind] = &[
    pad!("pad_tap", "Tap to click", "touchpad trackpad", 2),
    pad!("pad_two", "Two-finger tap to right-click", "touchpad trackpad", 4),
    pad!("pad_corner", "Right-click in the corner", "touchpad trackpad bottom right", 5),
    pad!("pad_drag", "Tap twice and drag", "touchpad trackpad select", 3),
    pad!("pad_pan", "Scroll with two fingers", "touchpad trackpad", 7),
    pad!("pad_reverse", "Reverse the scrolling", "touchpad trackpad natural direction", 9),
    pad!("pad_zoom", "Pinch to zoom", "touchpad trackpad", 8),
    pad!("pad_mouse", "Keep it on with a mouse plugged in", "touchpad trackpad", 0),
    kind!(
        "pad_speed",
        "Touchpad speed",
        "trackpad cursor pointer",
        "ms-settings:devices-touchpad",
        || pad_read(|p| p.speed.to_string()),
        |_, v| {
            let n = num(v)?.clamp(1, 20);
            pad_write(|p| p.speed = n)
        },
        |v| v.into(),
        slide::<1, 20>
    ),
    kind!(
        "pad_feel",
        "Touchpad sensitivity",
        "trackpad palm",
        "ms-settings:devices-touchpad",
        || pad_read(|p| p.sensitivity.to_string()),
        |_, v| {
            let n = num(v)?.min(4);
            pad_write(|p| p.sensitivity = n)
        },
        |v| named(&FEEL, v),
        |_, _| options(&FEEL)
    ),
    kind!(
        "hand",
        "The hand you write with",
        "pen stylus left right handed",
        "ms-settings:pen",
        || one(spi_get::<u32>(SPI_GETHANDEDNESS)?.to_string()),
        |_, v| spi_set(SPI_SETHANDEDNESS, 0, Some(num(v)?.min(1) as usize as *mut c_void)),
        |v| named(&HANDS, v),
        |_, _| options(&HANDS)
    ),
    kind!(
        "pen_show",
        "Show where the pen taps",
        "pen stylus visual effects ink",
        "ms-settings:pen",
        || one(on_off(spi_get::<u32>(SPI_GETPENVISUALIZATION)? != PENVISUALIZATION_OFF)),
        |_, v| spi_set(SPI_SETPENVISUALIZATION, 0, Some(if v == "on" { PENVISUALIZATION_ON } else { PENVISUALIZATION_OFF } as usize as *mut c_void)),
        on_off_text,
        switch
    ),
    kind!(
        "voice",
        "Voice that reads to you",
        "speech text to speech david zira",
        "ms-settings:speech",
        || match reg_text(HKEY_CURRENT_USER, VOICE, "DefaultTokenId") {
            Some(v) => one(v),
            None => Ok(vec![]),
        },
        |_, v| reg_set_text(VOICE, "DefaultTokenId", v),
        |v| voices().into_iter().find(|x| x.0 == v).map_or(v.rsplit('\\').next().unwrap_or(v).into(), |x| x.1),
        |_, _| Control::Pick(voices())
    ),
];

pub fn add_printer() -> Thing {
    Thing { id: "+".into(), name: "Add a printer".into(), note: "Opens the Windows wizard".into(), act: Act::AddPrinter, also: Act::None, signal: None }
}

pub fn drop_printer(name: &str) -> R<()> {
    let ask = PRINTER_DEFAULTSW { DesiredAccess: PRINTER_ALL_ACCESS, ..Default::default() };
    let mut h = PRINTER_HANDLE::default();
    unsafe {
        OpenPrinterW(&HSTRING::from(name), &mut h, Some(&ask)).map_err(wes("printer"))?;
        let done = DeletePrinter(h).map_err(wes("printer"));
        let _ = ClosePrinter(h);
        done
    }
}

fn good_server(s: &str) -> bool {
    (1..=253).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b".-:".contains(&b)) && !s.starts_with('-')
}

// Windows picks the type by itself and asks for the name and password the first time.
pub fn add_vpn(server: &str) -> R<()> {
    let server = server.trim();
    if !good_server(server) {
        return Err("Write it like vpn.example.com.".into());
    }
    let script = format!("$ErrorActionPreference = 'Stop'; Add-VpnConnection -Name '{server}' -ServerAddress '{server}' -RememberCredential");
    if shell(&script)? {
        Ok(())
    } else {
        Err("Windows didn't take that VPN.".into())
    }
}

pub fn drop_vpn(name: &str) -> R<()> {
    crate::extra::ras(unsafe { RasDeleteEntryW(None, &HSTRING::from(name)) })
}

pub fn repair() -> Vec<Thing> {
    let one = |id: &str, name: &str, note: &str, act| Thing { id: id.into(), name: name.into(), note: note.into(), act, also: Act::None, signal: None };
    vec![
        one("dns", "Clear the DNS cache", "Helps when a website moved and won't open", Act::ClearDns),
        one("network", "Repair the network", "Puts Windows' network settings back to how they came. Wi-Fi passwords stay", Act::FixNetwork),
    ]
}

pub fn quietly(file: &str, args: &[&str]) -> R<bool> {
    use std::os::windows::process::CommandExt;
    let no_window = windows::Win32::System::Threading::CREATE_NO_WINDOW.0;
    let done = std::process::Command::new(system_file(file)).args(args).creation_flags(no_window).status();
    done.map(|s| s.success()).map_err(|e| odd("command", e))
}

pub fn clear_dns() -> R<String> {
    type Flush = unsafe extern "system" fn() -> i32;
    let done = unsafe {
        let m = LoadLibraryW(w!("dnsapi.dll")).map_err(wes("dnsapi"))?;
        let f = GetProcAddress(m, s!("DnsFlushResolverCache")).ok_or_else(|| odd("dnsapi", "no flush"))?;
        std::mem::transmute::<unsafe extern "system" fn() -> isize, Flush>(f)()
    };
    if done != 0 {
        Ok("The DNS cache is empty now.".into())
    } else {
        Err("Windows couldn't clear it.".into())
    }
}

pub fn shell(script: &str) -> R<bool> {
    quietly(r"WindowsPowerShell\v1.0\powershell.exe", &["-NoProfile", "-NonInteractive", "-Command", script])
}

pub fn card_name(id: &str) -> Option<String> {
    reg_text(HKEY_LOCAL_MACHINE, &format!(r"{NET}\{id}\Connection"), "Name").filter(|n| !n.is_empty())
}

const DISABLED: &str = "22";

pub fn cards() -> R<Vec<Thing>> {
    let all = rows("SELECT GUID, Name, ConfigManagerErrorCode FROM Win32_NetworkAdapter WHERE PhysicalAdapter = TRUE", ["GUID", "Name", "ConfigManagerErrorCode"])?;
    let mut out: Vec<Thing> = all
        .into_iter()
        .filter_map(|[id, kind, state]| {
            let off = state == DISABLED;
            let note = format!("{} · {kind}", if off { "Off" } else { "On" });
            Some(Thing { name: card_name(&id)?, id, note, act: if off { Act::CardOn } else { Act::CardOff }, also: Act::None, signal: None })
        })
        .collect();
    out.sort_by_key(|t| t.name.to_lowercase());
    Ok(out)
}

pub fn cameras() -> R<Vec<Thing>> {
    let all = rows(
        "SELECT PNPDeviceID, Name, ConfigManagerErrorCode FROM Win32_PnPEntity WHERE PNPClass = 'Camera' OR PNPClass = 'Image'",
        ["PNPDeviceID", "Name", "ConfigManagerErrorCode"],
    )?;
    Ok(all
        .into_iter()
        .map(|[id, name, state]| {
            let off = state == DISABLED;
            Thing { id, name, note: if off { "Off" } else { "On" }.into(), act: if off { Act::CameraOn } else { Act::CameraOff }, also: Act::None, signal: None }
        })
        .collect())
}

pub fn activation() -> Vec<Thing> {
    const WINDOWS: GUID = GUID::from_u128(0x55c92734_d682_4d71_983e_d6ec3f16059f);
    let mut state = SL_GENUINE_STATE::default();
    let good = unsafe { SLIsGenuineLocal(&WINDOWS, &mut state, None) }.is_ok() && state == SL_GEN_STATE_IS_GENUINE;
    let name = if good { "Windows is activated" } else { "Windows isn't activated" };
    vec![Thing { id: "key".into(), name: name.into(), note: String::new(), act: Act::ProductKey, also: Act::None, signal: None }]
}

pub fn product_key() -> R<()> {
    start(&system_file("slui.exe"), "3")
}

pub fn recovery() -> Vec<Thing> {
    vec![Thing { id: "menu".into(), name: "Restart into the recovery menu".into(), note: "Safe mode, BIOS and repairs".into(), act: Act::Recover, also: Act::None, signal: None }]
}

pub fn recover() -> R<()> {
    start(&system_file("shutdown.exe"), "/r /o /t 0")
}
