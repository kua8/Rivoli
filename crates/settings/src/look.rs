use crate::win::*;
use crate::{on_off_text, one, switch, Kind, Spot};
use std::ffi::c_void;
use windows::core::BOOL;
use windows::Win32::Foundation::LPARAM;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
pub const ADVANCED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const COLOURS: &str = "ms-settings:colors";

fn light(name: &str) -> R<Vec<Spot>> {
    one(on_off(reg_dword(PERSONALIZE, name)? == Some(0)))
}

fn theme(name: &str, v: u32) -> R<()> {
    reg_set_dword(PERSONALIZE, name, v)?;
    broadcast("ImmersiveColorSet");
    Ok(())
}

fn taskbar(message: u32, state: isize) -> usize {
    let mut d = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, lParam: LPARAM(state), ..Default::default() };
    unsafe { SHAppBarMessage(message, &mut d) }
}

pub const KINDS: [Kind; 8] = [
    Kind {
        id: "app_dark",
        name: "Dark mode for apps",
        words: "theme light black white colour color night",
        link: COLOURS,
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || light("AppsUseLightTheme"),
        write: |_, v| theme("AppsUseLightTheme", (v != "on") as u32),
        show: on_off_text,
        control: switch,
    },
    Kind {
        id: "system_dark",
        name: "Dark mode for the taskbar",
        words: "theme light black white colour color start windows night",
        link: COLOURS,
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || light("SystemUsesLightTheme"),
        write: |_, v| theme("SystemUsesLightTheme", (v != "on") as u32),
        show: on_off_text,
        control: switch,
    },
    Kind {
        id: "transparency",
        name: "Transparency effects",
        words: "blur glass acrylic see through",
        link: COLOURS,
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || one(on_off(reg_dword(PERSONALIZE, "EnableTransparency")? != Some(0))),
        write: |_, v| theme("EnableTransparency", (v == "on") as u32),
        show: on_off_text,
        control: switch,
    },
    Kind {
        id: "animations",
        name: "Animation effects",
        words: "motion movement fade speed",
        link: "ms-settings:easeofaccess-visualeffects",
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || one(on_off(spi_get::<BOOL>(SPI_GETCLIENTAREAANIMATION)?.as_bool())),
        write: |_, v| spi_set(SPI_SETCLIENTAREAANIMATION, 0, Some((v == "on") as usize as *mut c_void)),
        show: on_off_text,
        control: switch,
    },
    Kind {
        id: "file_ext",
        name: "Show file extensions",
        words: "explorer names txt exe hidden folder",
        link: "ms-settings:developers",
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || one(on_off(reg_dword(ADVANCED, "HideFileExt")? == Some(0))),
        write: |_, v| {
            reg_set_dword(ADVANCED, "HideFileExt", (v != "on") as u32)?;
            unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
            Ok(())
        },
        show: on_off_text,
        control: switch,
    },
    Kind {
        id: "hidden_files",
        name: "Show hidden files",
        words: "explorer folder secret appdata",
        link: "ms-settings:developers",
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || one(on_off(reg_dword(ADVANCED, "Hidden")? == Some(1))),
        write: |_, v| {
            reg_set_dword(ADVANCED, "Hidden", if v == "on" { 1 } else { 2 })?;
            unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
            Ok(())
        },
        show: on_off_text,
        control: switch,
    },
    Kind {
        id: "taskbar_hide",
        name: "Automatically hide the taskbar",
        words: "auto hide bar bottom",
        link: "ms-settings:taskbar",
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || one(on_off(taskbar(ABM_GETSTATE, 0) & ABS_AUTOHIDE as usize != 0)),
        write: |_, v| {
            taskbar(ABM_SETSTATE, if v == "on" { ABS_AUTOHIDE } else { ABS_ALWAYSONTOP } as isize);
            Ok(())
        },
        show: on_off_text,
        control: switch,
    },
    Kind {
        id: "snap",
        name: "Snap windows",
        words: "multitasking arrange half side corner",
        link: "ms-settings:multitasking",
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || one(on_off(spi_get::<BOOL>(SPI_GETWINARRANGING)?.as_bool())),
        write: |_, v| spi_set(SPI_SETWINARRANGING, (v == "on") as u32, None),
        show: on_off_text,
        control: switch,
    },
];
