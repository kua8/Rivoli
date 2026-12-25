use crate::win::*;
use crate::{kind, one, slow, Control, Kind};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows::core::{Interface, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::*;
use windows::Win32::Security::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::System::Time::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SPI_SETDESKWALLPAPER;

pub const FORMATS: &str = r"Control Panel\International";
const ZONES: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Time Zones";
const LINK: &str = "ms-settings:regionformatting";
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const CLOCKS: [(&str, &str); 4] = [("HH:mm", "09:30, 24 hours"), ("H:mm", "9:30, 24 hours"), ("h:mm tt", "9:30 AM"), ("hh:mm tt", "09:30 AM")];
const DATES: [&str; 8] = ["dd/MM/yyyy", "d/M/yyyy", "dd.MM.yyyy", "d.M.yyyy", "d.M.yy", "M/d/yyyy", "yyyy-MM-dd", "dd-MMM-yy"];
const FITS: [(i32, &str); 6] = [(4, "Fill"), (3, "Fit"), (2, "Stretch"), (1, "Tile"), (0, "Center"), (5, "Span")];

fn format(name: &str) -> R<String> {
    reg_text(windows::Win32::System::Registry::HKEY_CURRENT_USER, FORMATS, name).ok_or_else(|| format!("{name} is missing"))
}

fn set_format(what: u32, v: &str) -> R<()> {
    unsafe { SetLocaleInfoW(LOCALE_USER_DEFAULT, what, &HSTRING::from(v)) }.map_err(wes("SetLocaleInfo"))?;
    broadcast("intl");
    Ok(())
}

fn zone_now() -> R<DYNAMIC_TIME_ZONE_INFORMATION> {
    let mut z = DYNAMIC_TIME_ZONE_INFORMATION::default();
    unsafe { GetDynamicTimeZoneInformation(&mut z) };
    Ok(z)
}

fn zone_text(key: &str) -> String {
    reg_text(HKEY_LOCAL_MACHINE, &format!(r"{ZONES}\{key}"), "Display").filter(|t| !t.starts_with('@')).unwrap_or_else(|| key.into())
}

fn zones() -> &'static [DYNAMIC_TIME_ZONE_INFORMATION] {
    static ALL: OnceLock<Vec<DYNAMIC_TIME_ZONE_INFORMATION>> = OnceLock::new();
    ALL.get_or_init(find_zones)
}

fn find_zones() -> Vec<DYNAMIC_TIME_ZONE_INFORMATION> {
    let mut out = vec![];
    for i in 0.. {
        let mut z = DYNAMIC_TIME_ZONE_INFORMATION::default();
        if unsafe { EnumDynamicTimeZoneInformation(i, &mut z) } != 0 {
            break;
        }
        out.push(z);
    }
    out.sort_by_key(|z| -z.Bias);
    out
}

fn zone_write(_: &str, v: &str) -> R<()> {
    let mut to = *zones().iter().find(|z| wide(&z.TimeZoneKeyName) == v).ok_or("Windows doesn't know that time zone.")?;
    to.DynamicDaylightTimeDisabled = zone_now()?.DynamicDaylightTimeDisabled;
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token).map_err(wes("OpenProcessToken"))?;
        let mut p = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
        p.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        let done = LookupPrivilegeValueW(PCWSTR::null(), SE_TIME_ZONE_NAME, &mut p.Privileges[0].Luid)
            .and_then(|_| AdjustTokenPrivileges(token, false, Some(&p), 0, None, None))
            .and_then(|_| SetDynamicTimeZoneInformation(&to));
        let _ = CloseHandle(token);
        done.map_err(wes("time zone"))?;
    }
    broadcast("intl");
    Ok(())
}

pub fn now_text() -> String {
    let part = |date: bool| {
        let mut b = [0u16; 80];
        unsafe {
            if date {
                GetDateFormatEx(PCWSTR::null(), DATE_LONGDATE, None, None, Some(&mut b), PCWSTR::null());
            } else {
                GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, None, None, Some(&mut b));
            }
        }
        wide(&b)
    };
    format!("{}, {}", part(true), part(false))
}

fn desktop() -> R<IDesktopWallpaper> {
    unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }.map_err(wes("DesktopWallpaper"))
}

fn text(p: windows::core::PWSTR) -> String {
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

fn pictures() -> R<Vec<crate::Spot>> {
    let d = desktop()?;
    let names = crate::display::screens().unwrap_or_default();
    let mut out = vec![];
    unsafe {
        for i in 0..d.GetMonitorDevicePathCount().map_err(wes("wallpaper"))? {
            let Ok(id) = d.GetMonitorDevicePathAt(i).map(text) else { continue };
            // Screens that were unplugged are still in this list, without a place.
            if d.GetMonitorRECT(&HSTRING::from(&id)).is_err() {
                continue;
            }
            let place = names.iter().find(|s| s.path.eq_ignore_ascii_case(&id)).map_or(format!("Screen {}", i + 1), |s| s.name.clone());
            let value = d.GetWallpaper(&HSTRING::from(&id)).map(text).unwrap_or_default();
            out.push(crate::Spot { part: id, place, value });
        }
    }
    Ok(out)
}

// Back to a plain color.
fn no_picture(part: &str) -> R<()> {
    // This takes the picture off every screen. An empty SetWallpaper is for one, but Windows then puts its own picture there.
    if pictures()?.iter().any(|s| s.part != part && !s.value.is_empty()) {
        return Err(odd("wallpaper", "another screen still has a picture"));
    }
    let off = || {
        let mut none = [0u16];
        spi_set(SPI_SETDESKWALLPAPER, 0, Some(none.as_mut_ptr().cast()))
    };
    until_it_stays(off, || Ok(pictures()?.iter().all(|s| s.value.is_empty())))
}

// Windows can still be busy with a picture from a moment ago, and puts that one up after this.
fn until_it_stays(set: impl Fn() -> R<()>, is_set: impl Fn() -> R<bool>) -> R<()> {
    let from = Instant::now();
    loop {
        set()?;
        let mut stays = true;
        for _ in 0..12 {
            std::thread::sleep(Duration::from_millis(100));
            if !is_set()? {
                stays = false;
                break;
            }
        }
        if stays || from.elapsed() > Duration::from_secs(8) {
            return Ok(());
        }
    }
}

pub const KINDS: &[Kind] = &[
    slow(kind!("time_zone", "Time zone", "clock utc gmt city", "ms-settings:dateandtime", || one(wide(&zone_now()?.TimeZoneKeyName)), zone_write, zone_text, |_, _| {
        Control::Pick(zones().iter().map(|z| wide(&z.TimeZoneKeyName)).map(|k| (k.clone(), zone_text(&k))).collect())
    })),
    kind!(
        "clock_format",
        "Time format",
        "clock 24 hour 12 am pm",
        LINK,
        || one(format("sShortTime")?),
        |_, v| set_format(LOCALE_SSHORTTIME, v),
        |v| CLOCKS.iter().find(|c| c.0 == v).map_or(v, |c| c.1).into(),
        |_, v| {
            let mut all: Vec<_> = CLOCKS.iter().map(|c| (c.0.to_string(), c.1.to_string())).collect();
            if !all.iter().any(|c| c.0 == v) {
                all.insert(0, (v.into(), v.into()));
            }
            Control::Pick(all)
        }
    ),
    kind!("date_format", "Short date", "day month year format", LINK, || one(format("sShortDate")?), |_, v| set_format(LOCALE_SSHORTDATE, v), |v| v.into(), |_, v| {
        let mut all: Vec<_> = DATES.iter().map(|d| (d.to_string(), d.to_string())).collect();
        if !DATES.contains(&v) {
            all.insert(0, (v.into(), v.into()));
        }
        Control::Pick(all)
    }),
    kind!(
        "first_day",
        "First day of the week",
        "calendar monday sunday",
        LINK,
        || one(format("iFirstDayOfWeek")?),
        |_, v| set_format(LOCALE_IFIRSTDAYOFWEEK, v),
        |v| v.parse::<usize>().ok().and_then(|i| DAYS.get(i)).map_or(v, |d| d).into(),
        |_, _| Control::Pick(DAYS.iter().enumerate().map(|(i, d)| (i.to_string(), d.to_string())).collect())
    ),
    slow(kind!(
        "wallpaper",
        "Background picture",
        "wallpaper desktop image photo",
        "ms-settings:personalization-background",
        pictures,
        |part, v| {
            if v.is_empty() {
                return no_picture(part);
            }
            if !std::path::Path::new(v).is_file() {
                return Err("That picture isn't there any more.".into());
            }
            unsafe { desktop()?.SetWallpaper(&HSTRING::from(part), &HSTRING::from(v)) }.map_err(wes("wallpaper"))
        },
        |v| std::path::Path::new(v).file_name().map_or("None".into(), |n| n.to_string_lossy().into()),
        |_, _| Control::Picture
    )),
    slow(kind!(
        "wallpaper_fit",
        "Picture fit",
        "wallpaper background fill stretch center tile span",
        "ms-settings:personalization-background",
        || one(unsafe { desktop()?.GetPosition() }.map_err(wes("wallpaper"))?.0.to_string()),
        |_, v| unsafe { desktop()?.SetPosition(DESKTOP_WALLPAPER_POSITION(num(v)? as i32)) }.map_err(wes("wallpaper")),
        |v| FITS.iter().find(|f| f.0.to_string() == v).map_or(v, |f| f.1).into(),
        |_, _| Control::Pick(FITS.iter().map(|f| (f.0.to_string(), f.1.into())).collect())
    )),
];

pub fn choose_picture() -> Option<String> {
    choose("Pictures", "*.jpg;*.jpeg;*.png;*.bmp;*.gif;*.webp;*.heic;*.tif;*.tiff")
}

pub fn choose_where(name: &str, files: &str, called: &str) -> Option<String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_ALL).ok()?;
        let (name, spec) = (HSTRING::from(name), HSTRING::from(files));
        let types = [Common::COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(spec.as_ptr()) }];
        d.SetFileTypes(&types).ok()?;
        d.SetDefaultExtension(&HSTRING::from(files.trim_start_matches("*."))).ok()?;
        d.SetFileName(&HSTRING::from(called)).ok()?;
        d.Show(None).ok()?;
        let item: IShellItem = d.GetResult().ok()?;
        Some(text(item.GetDisplayName(SIGDN_FILESYSPATH).ok()?))
    }
}

pub fn choose(name: &str, files: &str) -> Option<String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()?;
        let (name, spec) = (HSTRING::from(name), HSTRING::from(files));
        let types = [Common::COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(spec.as_ptr()) }];
        d.SetFileTypes(&types).ok()?;
        d.Show(None).ok()?;
        let item: IShellItem = d.GetResult().ok()?.cast().ok()?;
        Some(text(item.GetDisplayName(SIGDN_FILESYSPATH).ok()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn a_late_picture_does_not_win() {
        let now = Arc::new(Mutex::new("old"));
        let late = now.clone();
        let windows = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            *late.lock().unwrap() = "old";
        });
        let set = || {
            *now.lock().unwrap() = "";
            Ok(())
        };
        until_it_stays(set, || Ok(now.lock().unwrap().is_empty())).unwrap();
        windows.join().unwrap();
        assert_eq!(*now.lock().unwrap(), "");
    }
}
