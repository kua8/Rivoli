use crate::win::*;
use crate::{one, Control, Kind, Spot};
use std::ffi::c_void;
use windows::core::{s, w, GUID};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Power::*;

const LINK: &str = "ms-settings:powersleep";
const SUB_VIDEO: GUID = GUID::from_u128(0x7516b95f_f776_4464_8c53_06167f40cc99);
pub const VIDEO_IDLE: GUID = GUID::from_u128(0x3c0bc021_c8a8_4e07_a973_6b14cbcb2b7e);
const SUB_SLEEP: GUID = GUID::from_u128(0x238c9fa8_0aad_41ed_83f4_97be242c8f20);
pub const SLEEP_IDLE: GUID = GUID::from_u128(0x29f6c1db_86da_48c5_9fdb_f2b67b1f44da);
const TIMES: [u32; 13] = [60, 120, 180, 300, 600, 900, 1200, 1800, 2700, 3600, 7200, 18000, 0];
const MODES: [(&str, &str); 3] = [
    ("961CC777-2547-4F9D-8174-7D86181B8A7A", "Best power efficiency"),
    ("00000000-0000-0000-0000-000000000000", "Balanced"),
    ("DED574B5-45A0-4F42-8737-46345C09C238", "Best performance"),
];

pub fn scheme() -> R<GUID> {
    unsafe {
        let mut p = std::ptr::null_mut();
        code("PowerGetActiveScheme", PowerGetActiveScheme(None, &mut p))?;
        let g = *p;
        let _ = LocalFree(Some(HLOCAL(p as *mut c_void)));
        Ok(g)
    }
}

fn timeout_read(group: &GUID, idle: &GUID) -> R<Vec<Spot>> {
    let s = scheme()?;
    let mut v = 0;
    code("PowerReadACValueIndex", unsafe { PowerReadACValueIndex(None, Some(&s), Some(group), Some(idle), &mut v) })?;
    Ok(vec![Spot { part: format!("{s:?}"), place: "Plugged in".into(), value: v.to_string() }])
}

fn timeout_write(group: &GUID, idle: &GUID, part: &str, v: &str) -> R<()> {
    let g = GUID::try_from(part).map_err(|_| "bad power plan")?;
    unsafe {
        code("PowerWriteACValueIndex", PowerWriteACValueIndex(None, &g, Some(group), Some(idle), num(v)?))?;
        if scheme()? == g {
            code("PowerSetActiveScheme", PowerSetActiveScheme(None, Some(&g)))?;
        }
    }
    Ok(())
}

fn times(_: &str, v: &str) -> Control {
    let mut all: Vec<u32> = TIMES.to_vec();
    if let Some(n) = num(v).ok().filter(|n| !all.contains(n)) {
        all.insert(all.iter().position(|t| *t > n || *t == 0).unwrap_or(0), n);
    }
    Control::Pick(all.iter().map(|t| (t.to_string(), time(&t.to_string()))).collect())
}

fn time(v: &str) -> String {
    let many = |n: u32, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    match num(v) {
        Ok(0) => "Never".into(),
        Ok(s) if s % 3600 == 0 => many(s / 3600, "hour"),
        Ok(s) if s % 60 == 0 => many(s / 60, "minute"),
        Ok(s) => many(s, "second"),
        Err(_) => v.into(),
    }
}

type GetMode = unsafe extern "system" fn(*mut GUID) -> u32;
type SetMode = unsafe extern "system" fn(*const GUID) -> u32;

fn mode_calls() -> R<(GetMode, SetMode)> {
    unsafe {
        let m = LoadLibraryW(w!("powrprof.dll")).map_err(wes("powrprof"))?;
        let find = |a, b| GetProcAddress(m, a).or_else(|| GetProcAddress(m, b));
        let g = find(s!("PowerGetUserConfiguredACPowerMode"), s!("PowerGetEffectiveOverlayScheme"));
        let s = find(s!("PowerSetUserConfiguredACPowerMode"), s!("PowerSetActiveOverlayScheme"));
        match (g, s) {
            (Some(g), Some(s)) => {
                Ok((std::mem::transmute::<unsafe extern "system" fn() -> isize, GetMode>(g), std::mem::transmute::<unsafe extern "system" fn() -> isize, SetMode>(s)))
            }
            _ => Err("This Windows has no power mode.".into()),
        }
    }
}

pub const KINDS: [Kind; 3] = [
    Kind {
        id: "screen_timeout",
        name: "Turn the screen off after",
        words: "sleep timeout idle power monitor",
        link: LINK,
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || timeout_read(&SUB_VIDEO, &VIDEO_IDLE),
        write: |part, v| timeout_write(&SUB_VIDEO, &VIDEO_IDLE, part, v),
        show: time,
        control: times,
    },
    Kind {
        id: "sleep_after",
        name: "Put the PC to sleep after",
        words: "sleep timeout idle power standby",
        link: LINK,
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || timeout_read(&SUB_SLEEP, &SLEEP_IDLE),
        write: |part, v| timeout_write(&SUB_SLEEP, &SLEEP_IDLE, part, v),
        show: time,
        control: times,
    },
    Kind {
        id: "power_mode",
        name: "Power mode",
        words: "performance battery efficiency fast saver",
        link: LINK,
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || {
            let mut g = GUID::zeroed();
            code("power mode", WIN32_ERROR(unsafe { mode_calls()?.0(&mut g) }))?;
            one(format!("{g:?}"))
        },
        write: |_, v| {
            let g = GUID::try_from(v).map_err(|_| "bad power mode")?;
            code("power mode", WIN32_ERROR(unsafe { mode_calls()?.1(&g) }))
        },
        show: |v| MODES.iter().find(|m| m.0.eq_ignore_ascii_case(v)).map_or("Custom", |m| m.1).into(),
        control: |_, _| Control::Pick(MODES.iter().map(|m| (m.0.into(), m.1.into())).collect()),
    },
];
