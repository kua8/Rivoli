use crate::win::*;
use crate::{Control, Kind, Spot};
use std::time::Duration;
use windows::core::{BOOL, PCWSTR};
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;

const LINK: &str = "ms-settings:display";
const PERCENT: [u32; 12] = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500];
const INTERLACED: u32 = 2;

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub path: String,
    pub name: String,
    pub main: bool,
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub hz: u32,
    gdi: String,
    adapter: LUID,
    source: u32,
    target: u32,
}

fn header(ty: i32, size: usize, adapter: LUID, id: u32) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(ty), size: size as u32, adapterId: adapter, id }
}

fn get(h: &mut DISPLAYCONFIG_DEVICE_INFO_HEADER) -> bool {
    unsafe { DisplayConfigGetDeviceInfo(h) == 0 }
}

type Setup = (Vec<DISPLAYCONFIG_PATH_INFO>, Vec<DISPLAYCONFIG_MODE_INFO>);

fn setup() -> R<Setup> {
    let (mut p, mut m) = (0, 0);
    unsafe {
        code("GetDisplayConfigBufferSizes", GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut p, &mut m))?;
        let mut pa = vec![DISPLAYCONFIG_PATH_INFO::default(); p as usize];
        let mut ma = vec![DISPLAYCONFIG_MODE_INFO::default(); m as usize];
        code("QueryDisplayConfig", QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut p, pa.as_mut_ptr(), &mut m, ma.as_mut_ptr(), None))?;
        pa.truncate(p as usize);
        ma.truncate(m as usize);
        Ok((pa, ma))
    }
}

fn z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn mode_of(gdi: &str, which: ENUM_DISPLAY_SETTINGS_MODE) -> Option<DEVMODEW> {
    let mut m = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    unsafe { EnumDisplaySettingsW(PCWSTR(z(gdi).as_ptr()), which, &mut m) }.as_bool().then_some(m)
}

fn current(gdi: &str) -> R<DEVMODEW> {
    mode_of(gdi, ENUM_CURRENT_SETTINGS).ok_or_else(|| "Windows didn't say how this screen is set up.".into())
}

fn place(m: &DEVMODEW) -> POINTL {
    unsafe { m.Anonymous1.Anonymous2.dmPosition }
}

pub fn screens() -> R<Vec<Screen>> {
    let mut out: Vec<Screen> = vec![];
    for p in setup()?.0 {
        let (s, t) = (p.sourceInfo, p.targetInfo);
        let mut a = DISPLAYCONFIG_SOURCE_DEVICE_NAME { header: header(1, size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>(), s.adapterId, s.id), ..Default::default() };
        let mut b = DISPLAYCONFIG_TARGET_DEVICE_NAME { header: header(2, size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>(), t.adapterId, t.id), ..Default::default() };
        if !get(&mut a.header) || !get(&mut b.header) {
            continue;
        }
        let gdi = wide(&a.viewGdiDeviceName);
        let m = current(&gdi)?;
        let at = place(&m);
        let name = wide(&b.monitorFriendlyDeviceName);
        out.push(Screen {
            path: wide(&b.monitorDevicePath),
            name: if name.is_empty() { "Built-in screen".into() } else { name },
            main: at.x == 0 && at.y == 0,
            x: at.x,
            y: at.y,
            w: m.dmPelsWidth,
            h: m.dmPelsHeight,
            hz: m.dmDisplayFrequency,
            gdi,
            adapter: s.adapterId,
            source: s.id,
            target: t.id,
        });
    }
    let names: Vec<String> = out.iter().map(|s| s.name.clone()).collect();
    for (i, s) in out.iter_mut().enumerate() {
        if names.iter().filter(|n| **n == s.name).count() > 1 {
            s.name = format!("{} ({})", s.name, names[..=i].iter().filter(|n| **n == names[i]).count());
        }
    }
    out.sort_by_key(|s| !s.main);
    Ok(out)
}

fn find(part: &str) -> R<Screen> {
    screens()?.into_iter().find(|s| s.path == part).ok_or_else(|| "That screen isn't connected.".into())
}

fn each(f: impl Fn(&Screen) -> R<Option<String>>) -> R<Vec<Spot>> {
    let mut out = vec![];
    for s in screens()? {
        if let Some(value) = f(&s)? {
            out.push(Spot { part: s.path, place: s.name, value });
        }
    }
    Ok(out)
}

fn modes(gdi: &str) -> Vec<DEVMODEW> {
    let depth = current(gdi).map_or(32, |m| m.dmBitsPerPel);
    (0..).map_while(|i| mode_of(gdi, ENUM_DISPLAY_SETTINGS_MODE(i))).filter(|m| m.dmBitsPerPel == depth && unsafe { m.Anonymous2.dmDisplayFlags } & INTERLACED == 0).collect()
}

fn change(gdi: Option<&str>, m: Option<&DEVMODEW>, flags: CDS_TYPE) -> R<()> {
    let name = gdi.map(z);
    let at = name.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr()));
    let r = unsafe { ChangeDisplaySettingsExW(at, m.map(|m| m as *const _), None, flags, None) };
    if r == DISP_CHANGE_SUCCESSFUL {
        Ok(())
    } else {
        Err("This screen didn't accept that.".into())
    }
}

fn apply(s: &Screen, w: u32, h: u32, hz: u32) -> R<()> {
    let mut m = current(&s.gdi)?;
    (m.dmPelsWidth, m.dmPelsHeight, m.dmDisplayFrequency) = (w, h, hz);
    m.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_BITSPERPEL | DM_DISPLAYFREQUENCY;
    change(Some(&s.gdi), Some(&m), CDS_TEST)?;
    change(Some(&s.gdi), Some(&m), CDS_TYPE(0))
}

fn layout(which: ENUM_DISPLAY_SETTINGS_MODE) -> Vec<(String, u32, u32, u32, i32, i32)> {
    let all = screens().unwrap_or_default();
    all.iter()
        .filter_map(|s| {
            let m = mode_of(&s.gdi, which)?;
            let at = place(&m);
            Some((s.gdi.clone(), m.dmPelsWidth, m.dmPelsHeight, m.dmDisplayFrequency, at.x, at.y))
        })
        .collect()
}

pub fn saved() -> bool {
    layout(ENUM_CURRENT_SETTINGS) == layout(ENUM_REGISTRY_SETTINGS)
}

pub fn back_to_saved() -> R<()> {
    change(None, None, CDS_TYPE(0))
}

pub fn keep() -> R<()> {
    let (paths, modes) = setup()?;
    arrange(&paths, &modes, SDC_APPLY | SDC_SAVE_TO_DATABASE | SDC_ALLOW_CHANGES)
}

fn arrange(paths: &[DISPLAYCONFIG_PATH_INFO], modes: &[DISPLAYCONFIG_MODE_INFO], how: SET_DISPLAY_CONFIG_FLAGS) -> R<()> {
    code("SetDisplayConfig", WIN32_ERROR(unsafe { SetDisplayConfig(Some(paths), Some(modes), how | SDC_USE_SUPPLIED_DISPLAY_CONFIG) } as u32))
}

fn rate_write(part: &str, v: &str) -> R<()> {
    let s = find(part)?;
    apply(&s, s.w, s.h, num(v)?)
}

fn rate_control(part: &str, v: &str) -> Control {
    let Ok(s) = find(part) else { return Control::Open };
    let mut all: Vec<u32> = modes(&s.gdi).iter().filter(|m| (m.dmPelsWidth, m.dmPelsHeight) == (s.w, s.h)).map(|m| m.dmDisplayFrequency).collect();
    all.extend(num(v).ok());
    all.sort_by(|a, b| b.cmp(a));
    all.dedup();
    Control::Pick(all.iter().map(|f| (f.to_string(), format!("{f} Hz"))).collect())
}

fn size(v: &str) -> R<(u32, u32)> {
    let (w, h) = v.split_once('x').ok_or("bad size")?;
    Ok((num(w)?, num(h)?))
}

fn size_write(part: &str, v: &str) -> R<()> {
    let s = find(part)?;
    let (w, h) = size(v)?;
    let rates: Vec<u32> = modes(&s.gdi).iter().filter(|m| (m.dmPelsWidth, m.dmPelsHeight) == (w, h)).map(|m| m.dmDisplayFrequency).collect();
    let hz = rates.iter().filter(|r| **r <= s.hz).max().or(rates.iter().min()).ok_or("This screen doesn't have that size.")?;
    apply(&s, w, h, *hz)
}

fn size_show(v: &str) -> String {
    v.replace('x', " × ")
}

fn size_control(part: &str, v: &str) -> Control {
    let Ok(s) = find(part) else { return Control::Open };
    let mut all: Vec<(u32, u32)> = modes(&s.gdi).iter().map(|m| (m.dmPelsWidth, m.dmPelsHeight)).filter(|m| m.0 >= 800 && m.1 >= 600).collect();
    all.extend(size(v).ok());
    all.sort_by(|a, b| b.cmp(a));
    all.dedup();
    Control::Pick(all.iter().map(|(w, h)| (format!("{w}x{h}"), format!("{w} × {h}"))).collect())
}

#[repr(C)]
#[derive(Default)]
struct ScaleGet {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    min: i32,
    cur: i32,
    max: i32,
}

#[repr(C)]
struct ScaleSet {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    rel: i32,
}

fn scale(s: &Screen) -> Option<ScaleGet> {
    let mut g = ScaleGet { header: header(-3, size_of::<ScaleGet>(), s.adapter, s.source), ..Default::default() };
    (get(&mut g.header) && g.min <= 0 && g.max >= 0 && (g.max - g.min) < PERCENT.len() as i32).then_some(g)
}

fn scale_read(s: &Screen) -> R<Option<String>> {
    Ok(scale(s).map(|g| PERCENT[(g.cur.clamp(g.min, g.max) - g.min) as usize].to_string()))
}

fn scale_write(part: &str, v: &str) -> R<()> {
    let s = find(part)?;
    let g = scale(&s).ok_or("Windows didn't say how big things are on this screen.")?;
    let want = num(v)?;
    let at = PERCENT.iter().position(|p| *p == want).ok_or("bad size")? as i32 + g.min;
    if at > g.max {
        return Err("That's too big for this screen.".into());
    }
    let set = ScaleSet { header: header(-4, size_of::<ScaleSet>(), s.adapter, s.source), rel: at };
    let r = unsafe { DisplayConfigSetDeviceInfo(&set.header) };
    if r == 0 {
        Ok(())
    } else {
        Err("Windows didn't accept that size.".into())
    }
}

fn scale_control(part: &str, _: &str) -> Control {
    let Some(g) = find(part).ok().and_then(|s| scale(&s)) else { return Control::Open };
    let best = -g.min as usize;
    let all = PERCENT[..=(g.max - g.min) as usize].iter().enumerate();
    Control::Pick(all.map(|(i, p)| (p.to_string(), format!("{p}%{}", if i == best { " (recommended)" } else { "" }))).collect())
}

#[repr(C)]
#[derive(Default)]
struct Colour {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    value: u32,
    encoding: u32,
    bits: u32,
    mode: u32,
}

#[repr(C)]
struct Flag {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    value: u32,
}

// Types 15 and 16 are Windows 11 24H2; 9 and 10 are the calls before it.
fn hdr_read(s: &Screen) -> R<Option<String>> {
    let mut g = Colour { header: header(15, size_of::<Colour>(), s.adapter, s.target), ..Default::default() };
    if get(&mut g.header) {
        return Ok((g.value >> 4 & 1 == 1 && g.value >> 3 & 1 == 0).then(|| on_off(g.value >> 5 & 1 == 1)));
    }
    let mut g = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO { header: header(9, size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>(), s.adapter, s.target), ..Default::default() };
    if !get(&mut g.header) {
        return Ok(None);
    }
    let v = unsafe { g.Anonymous.value };
    Ok((v & 1 == 1).then(|| on_off(v >> 1 & 1 == 1)))
}

fn hdr_write(part: &str, v: &str) -> R<()> {
    let s = find(part)?;
    for ty in [16, 10] {
        let set = Flag { header: header(ty, size_of::<Flag>(), s.adapter, s.target), value: (v == "on") as u32 };
        if unsafe { DisplayConfigSetDeviceInfo(&set.header) } == 0 {
            return Ok(());
        }
    }
    Err("Windows didn't accept the HDR change.".into())
}

unsafe extern "system" fn collect(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
    (*(l.0 as *mut Vec<HMONITOR>)).push(m);
    true.into()
}

fn with_panel<T>(gdi: &str, f: impl FnOnce(HANDLE) -> R<T>) -> R<T> {
    unsafe {
        let mut all: Vec<HMONITOR> = vec![];
        let _ = EnumDisplayMonitors(None, None, Some(collect), LPARAM(&raw mut all as isize));
        let h = all.into_iter().find(|h| {
            let mut i = MONITORINFOEXW::default();
            i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            GetMonitorInfoW(*h, (&raw mut i).cast()).as_bool() && wide(&i.szDevice) == gdi
        });
        let h = h.ok_or("screen not found")?;
        let mut n = 0;
        GetNumberOfPhysicalMonitorsFromHMONITOR(h, &mut n).map_err(wes("GetNumberOfPhysicalMonitors"))?;
        let mut v = vec![PHYSICAL_MONITOR::default(); n as usize];
        GetPhysicalMonitorsFromHMONITOR(h, &mut v).map_err(wes("GetPhysicalMonitors"))?;
        let first = v.first().map(|p| p.hPhysicalMonitor);
        let r = first.ok_or_else(|| "no panel".to_string()).and_then(f);
        let _ = DestroyPhysicalMonitors(&v);
        r
    }
}

fn bright(gdi: &str) -> R<(u32, u32, u32)> {
    with_panel(gdi, |h| {
        for _ in 0..4 {
            let (mut a, mut b, mut c) = (0, 0, 0);
            if unsafe { GetMonitorBrightness(h, &mut a, &mut b, &mut c) } != 0 && c > a {
                return Ok((a, b, c));
            }
            std::thread::sleep(Duration::from_millis(60));
        }
        Err("This screen doesn't let apps change its brightness.".into())
    })
}

fn bright_read(s: &Screen) -> R<Option<String>> {
    Ok(bright(&s.gdi).ok().map(|(lo, at, hi)| ((at.saturating_sub(lo) * 100 + (hi - lo) / 2) / (hi - lo)).to_string()))
}

fn bright_write(part: &str, v: &str) -> R<()> {
    let s = find(part)?;
    let (lo, _, hi) = bright(&s.gdi)?;
    let to = lo + (num(v)?.min(100) * (hi - lo) + 50) / 100;
    with_panel(&s.gdi, |h| if unsafe { SetMonitorBrightness(h, to) } != 0 { Ok(()) } else { Err("The screen didn't accept that brightness.".into()) })
}

const TURNS: [&str; 4] = ["Landscape", "Portrait", "Landscape, flipped", "Portrait, flipped"];

fn turn_read(s: &Screen) -> R<Option<String>> {
    let m = current(&s.gdi)?;
    Ok(Some(unsafe { m.Anonymous1.Anonymous2.dmDisplayOrientation }.0.to_string()))
}

fn turn_write(part: &str, v: &str) -> R<()> {
    let s = find(part)?;
    let mut m = current(&s.gdi)?;
    let to = num(v)?;
    let was = unsafe { m.Anonymous1.Anonymous2.dmDisplayOrientation }.0;
    if (was ^ to) & 1 == 1 {
        std::mem::swap(&mut m.dmPelsWidth, &mut m.dmPelsHeight);
    }
    m.Anonymous1.Anonymous2.dmDisplayOrientation = DEVMODE_DISPLAY_ORIENTATION(to);
    m.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYORIENTATION;
    change(Some(&s.gdi), Some(&m), CDS_TEST)?;
    change(Some(&s.gdi), Some(&m), CDS_TYPE(0))
}

fn main_read() -> R<Vec<Spot>> {
    let all = screens()?;
    if all.len() < 2 {
        return Ok(vec![]);
    }
    crate::one(all.into_iter().find(|s| s.main).ok_or("no main screen")?.path)
}

// The main screen is the one at 0, 0, so all of them move at once.
fn make_main(to: &Screen, how: SET_DISPLAY_CONFIG_FLAGS) -> R<()> {
    let (paths, mut modes) = setup()?;
    for m in modes.iter_mut().filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE) {
        let at = unsafe { &mut m.Anonymous.sourceMode.position };
        (at.x, at.y) = (at.x - to.x, at.y - to.y);
    }
    arrange(&paths, &modes, how)
}

fn main_write(_: &str, v: &str) -> R<()> {
    make_main(&find(v)?, SDC_APPLY | SDC_SAVE_TO_DATABASE | SDC_ALLOW_CHANGES)
}

const SIDES: [(&str, &str); 4] =
    [("left", "Left of the main screen"), ("right", "Right of the main screen"), ("above", "Above the main screen"), ("below", "Below the main screen")];

fn side_read() -> R<Vec<Spot>> {
    let all = screens()?;
    let [main, s] = &all[..] else { return Ok(vec![]) };
    let value = match s {
        s if s.x + s.w as i32 <= 0 => "left",
        s if s.x >= main.w as i32 => "right",
        s if s.y < 0 => "above",
        _ => "below",
    };
    Ok(vec![Spot { part: s.path.clone(), place: s.name.clone(), value: value.into() }])
}

fn side_write(part: &str, v: &str) -> R<()> {
    let (s, m) = beside(part, v)?;
    change(Some(&s.gdi), Some(&m), CDS_TYPE(0))
}

fn beside(part: &str, v: &str) -> R<(Screen, DEVMODEW)> {
    let main = screens()?.into_iter().find(|s| s.main).ok_or("no main screen")?;
    let s = find(part)?;
    let (mw, mh, w, h) = (main.w as i32, main.h as i32, s.w as i32, s.h as i32);
    // Windows wants screens to touch, so the other direction stays where it was if it still overlaps.
    let (x, y) = (s.x.clamp(1 - w, mw - 1), s.y.clamp(1 - h, mh - 1));
    let to = match v {
        "left" => (-w, y),
        "right" => (mw, y),
        "above" => (x, -h),
        "below" => (x, mh),
        _ => return Err("unknown side".into()),
    };
    let mut m = current(&s.gdi)?;
    m.Anonymous1.Anonymous2.dmPosition = POINTL { x: to.0, y: to.1 };
    m.dmFields = DM_POSITION;
    Ok((s, m))
}

pub const KINDS: [Kind; 8] = [
    Kind {
        ask: true,
        ..crate::kind!(
            "position",
            "Where it stands",
            "arrange monitor left right second screen",
            LINK,
            side_read,
            side_write,
            |v| SIDES.iter().find(|s| s.0 == v).map_or(v, |s| s.1).into(),
            |_, _| Control::Pick(SIDES.iter().map(|s| (s.0.into(), s.1.into())).collect())
        )
    },
    Kind {
        id: "brightness",
        name: "Brightness",
        words: "screen monitor dim bright light backlight",
        link: LINK,
        ask: false,
        level: true,
        slow: true,
        admin: false,
        read: || each(bright_read),
        write: bright_write,
        show: crate::percent,
        control: crate::slide::<0, 100>,
    },
    Kind {
        id: "resolution",
        name: "Resolution",
        words: "screen monitor size pixels 1080p 1440p 4k display",
        link: LINK,
        ask: true,
        level: false,
        slow: false,
        admin: false,
        read: || each(|s| Ok(Some(format!("{}x{}", s.w, s.h)))),
        write: size_write,
        show: size_show,
        control: size_control,
    },
    Kind {
        id: "refresh_rate",
        name: "Refresh rate",
        words: "hz hertz fps smooth monitor screen display frequency 60 120 144 165 180 240",
        link: "ms-settings:display-advanced",
        ask: true,
        level: false,
        slow: false,
        admin: false,
        read: || each(|s| Ok(Some(s.hz.to_string()))),
        write: rate_write,
        show: |v| format!("{v} Hz"),
        control: rate_control,
    },
    Kind {
        id: "scaling",
        name: "Scaling",
        words: "scale zoom dpi text size bigger smaller percent display",
        link: LINK,
        ask: true,
        level: false,
        slow: false,
        admin: false,
        read: || each(scale_read),
        write: scale_write,
        show: crate::percent,
        control: scale_control,
    },
    Kind {
        id: "hdr",
        name: "HDR",
        words: "high dynamic range colour color screen display",
        link: "ms-settings:display-hdr",
        ask: true,
        level: false,
        slow: false,
        admin: false,
        read: || each(hdr_read),
        write: hdr_write,
        show: crate::on_off_text,
        control: crate::switch,
    },
    Kind {
        id: "orientation",
        name: "Orientation",
        words: "rotate turn portrait landscape screen monitor",
        link: LINK,
        ask: true,
        level: false,
        slow: false,
        admin: false,
        read: || each(turn_read),
        write: turn_write,
        show: |v| v.parse::<usize>().ok().and_then(|i| TURNS.get(i)).map_or(v, |t| t).into(),
        control: |_, _| Control::Pick(TURNS.iter().enumerate().map(|(i, t)| (i.to_string(), t.to_string())).collect()),
    },
    Kind {
        id: "main_screen",
        name: "Main screen",
        words: "primary monitor display taskbar first",
        link: LINK,
        ask: true,
        level: false,
        slow: false,
        admin: false,
        read: main_read,
        write: main_write,
        show: |v| find(v).map_or("Unknown screen".into(), |s| s.name),
        control: |_, _| Control::Pick(screens().unwrap_or_default().into_iter().map(|s| (s.path, s.name)).collect()),
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "asks Windows about the screens of this PC, changes nothing"]
    fn every_screen_can_be_the_main_one() {
        for s in screens().unwrap() {
            println!("{}: {:?}", s.name, make_main(&s, SDC_VALIDATE | SDC_ALLOW_CHANGES));
            assert!(make_main(&s, SDC_VALIDATE | SDC_ALLOW_CHANGES).is_ok());
        }
    }

    #[test]
    #[ignore = "asks Windows about the screens of this PC, changes nothing"]
    fn everything_in_the_lists_fits_the_screen() {
        let mut bad = vec![];
        for s in screens().unwrap() {
            let test = |m: DEVMODEW| change(Some(&s.gdi), Some(&m), CDS_TEST).is_ok();
            let picks = |c: Control| if let Control::Pick(o) = c { o.into_iter().map(|o| o.0).collect() } else { vec![] };
            for v in picks(size_control(&s.path, "")).into_iter().filter(|v| !v.is_empty()) {
                let (w, h) = size(&v).unwrap();
                let hz = modes(&s.gdi).iter().filter(|m| (m.dmPelsWidth, m.dmPelsHeight) == (w, h)).map(|m| m.dmDisplayFrequency).min().unwrap();
                let mut m = current(&s.gdi).unwrap();
                (m.dmPelsWidth, m.dmPelsHeight, m.dmDisplayFrequency) = (w, h, hz);
                m.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_BITSPERPEL | DM_DISPLAYFREQUENCY;
                if !test(m) { bad.push(format!("{} {v}", s.name)); }
            }
            for v in picks(rate_control(&s.path, "")) {
                let mut m = current(&s.gdi).unwrap();
                m.dmDisplayFrequency = num(&v).unwrap();
                m.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_BITSPERPEL | DM_DISPLAYFREQUENCY;
                if !test(m) { bad.push(format!("{} {v} Hz", s.name)); }
            }
            if !s.main {
                for (v, _) in SIDES {
                    if !test(beside(&s.path, v).unwrap().1) { bad.push(format!("{} {v}", s.name)); }
                }
            }
        }
        assert!(bad.is_empty(), "{bad:?}");
    }
}
