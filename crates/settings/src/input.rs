use crate::win::*;
use crate::{on_off_text, one, switch, Control, Kind};
use std::ffi::c_void;
use windows::Win32::UI::Accessibility::{SKF_HOTKEYACTIVE, STICKYKEYS};
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows::Win32::UI::WindowsAndMessaging::*;

const MOUSE: &str = "ms-settings:mousetouchpad";
const A_SCREEN: u32 = u32::MAX;

fn precision_write(_: &str, v: &str) -> R<()> {
    let n: Vec<i32> = v.split(',').map(|x| x.parse().map_err(|_| "bad value".to_string())).collect::<R<_>>()?;
    let mut a: [i32; 3] = n.try_into().map_err(|_| "bad value")?;
    spi_set(SPI_SETMOUSE, 0, Some((&raw mut a).cast()))
}

fn sticky() -> R<STICKYKEYS> {
    let mut s = STICKYKEYS { cbSize: size_of::<STICKYKEYS>() as u32, ..Default::default() };
    unsafe { SystemParametersInfoW(SPI_GETSTICKYKEYS, s.cbSize, Some((&raw mut s).cast()), Default::default()) }.map_err(wes("sticky keys"))?;
    Ok(s)
}

fn sticky_write(_: &str, v: &str) -> R<()> {
    let mut s = sticky()?;
    s.dwFlags = if v == "on" { s.dwFlags | SKF_HOTKEYACTIVE } else { s.dwFlags & !SKF_HOTKEYACTIVE };
    spi_set(SPI_SETSTICKYKEYS, s.cbSize, Some((&raw mut s).cast()))
}

const DELAYS: [(&str, &str); 4] = [("0", "Short"), ("1", "Medium"), ("2", "Long"), ("3", "Very long")];
const BUTTONS: [(&str, &str); 2] = [("0", "Left"), ("1", "Right")];

fn named(all: &[(&str, &str)], v: &str) -> String {
    all.iter().find(|o| o.0 == v).map_or(v, |o| o.1).into()
}

fn options(all: &[(&str, &str)]) -> Control {
    Control::Pick(all.iter().map(|o| (o.0.into(), o.1.into())).collect())
}

pub const KINDS: [Kind; 9] = [
    Kind {
        id: "main_button",
        name: "Primary mouse button",
        words: "mouse left right handed swap click",
        link: MOUSE,
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || one((if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { "1" } else { "0" }).into()),
        write: |_, v| spi_set(SPI_SETMOUSEBUTTONSWAP, num(v)?, None),
        show: |v| named(&BUTTONS, v),
        control: |_, _| options(&BUTTONS),
    },
    Kind {
        id: "pointer_speed",
        name: "Pointer speed",
        words: "mouse cursor sensitivity fast slow",
        link: MOUSE,
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || one(spi_get::<u32>(SPI_GETMOUSESPEED)?.to_string()),
        write: |_, v| spi_set(SPI_SETMOUSESPEED, 0, Some(num(v)?.clamp(1, 20) as usize as *mut c_void)),
        show: |v| v.into(),
        control: crate::slide::<1, 20>,
    },
    Kind {
        id: "pointer_precision",
        name: "Enhance pointer precision",
        words: "mouse acceleration cursor accel",
        link: MOUSE,
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || {
            let v = spi_get::<[i32; 3]>(SPI_GETMOUSE)?;
            one(format!("{},{},{}", v[0], v[1], v[2]))
        },
        write: precision_write,
        show: |v| if v.ends_with(",0") { "Off" } else { "On" }.into(),
        control: |_, v| {
            let on = !v.ends_with(",0");
            Control::Switch { on, other: if on { "0,0,0" } else { "6,10,1" }.into() }
        },
    },
    Kind {
        id: "scroll_lines",
        name: "Lines per scroll",
        words: "mouse wheel scrolling speed",
        link: MOUSE,
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || one(spi_get::<u32>(SPI_GETWHEELSCROLLLINES)?.to_string()),
        write: |_, v| spi_set(SPI_SETWHEELSCROLLLINES, num(v)?, None),
        show: |v| if num(v) == Ok(A_SCREEN) { "A screen at a time".into() } else { v.into() },
        control: crate::slide::<1, 20>,
    },
    Kind {
        id: "scroll_hover",
        name: "Scroll windows you hover over",
        words: "mouse wheel inactive background",
        link: MOUSE,
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || one(on_off(spi_get::<u32>(SPI_GETMOUSEWHEELROUTING)? == 2)),
        write: |_, v| spi_set(SPI_SETMOUSEWHEELROUTING, 0, Some((if v == "on" { 2usize } else { 0 }) as *mut c_void)),
        show: on_off_text,
        control: switch,
    },
    Kind {
        id: "double_click",
        name: "Double-click time",
        words: "mouse speed click",
        link: MOUSE,
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || one(unsafe { GetDoubleClickTime() }.to_string()),
        write: |_, v| spi_set(SPI_SETDOUBLECLICKTIME, num(v)?.clamp(200, 900), None),
        show: |v| format!("{v} ms"),
        control: crate::slide::<200, 900>,
    },
    Kind {
        id: "key_delay",
        name: "Delay before keys repeat",
        words: "keyboard typing hold wait",
        link: "ms-settings:keyboard",
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || one(spi_get::<u32>(SPI_GETKEYBOARDDELAY)?.to_string()),
        write: |_, v| spi_set(SPI_SETKEYBOARDDELAY, num(v)?.min(3), None),
        show: |v| named(&DELAYS, v),
        control: |_, _| options(&DELAYS),
    },
    Kind {
        id: "key_repeat",
        name: "Key repeat speed",
        words: "keyboard typing hold rate",
        link: "ms-settings:keyboard",
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || one(spi_get::<u32>(SPI_GETKEYBOARDSPEED)?.to_string()),
        write: |_, v| spi_set(SPI_SETKEYBOARDSPEED, num(v)?.min(31), None),
        show: |v| v.into(),
        control: crate::slide::<0, 31>,
    },
    Kind {
        id: "sticky",
        name: "Sticky Keys shortcut",
        words: "keyboard shift five times popup accessibility gaming",
        link: "ms-settings:easeofaccess-keyboard",
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || one(on_off(sticky()?.dwFlags.contains(SKF_HOTKEYACTIVE))),
        write: sticky_write,
        show: on_off_text,
        control: switch,
    },
];
