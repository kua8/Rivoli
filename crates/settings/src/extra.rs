use crate::more::{internet_changed, INTERNET};
use crate::things::{joined, size, Act, Thing};
use crate::win::*;
use std::path::{Path, PathBuf};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{AddFontResourceW, RemoveFontResourceW};
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::NetworkManagement::Rras::*;
use windows::Win32::Networking::WinSock::{AF_INET, AF_UNSPEC, SOCKADDR_IN, SOCKET_ADDRESS};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayoutList, HKL};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const FONTS: &str = r"Software\Microsoft\Windows NT\CurrentVersion\Fonts";
const LAYOUTS: &str = r"SYSTEM\CurrentControlSet\Control\Keyboard Layouts";

fn thing(id: &str, name: &str, note: &str, act: Act) -> Thing {
    Thing { id: id.into(), name: name.into(), note: note.into(), act, also: Act::None, signal: None }
}

pub fn ras(c: u32) -> R<()> {
    if c == 0 {
        return Ok(());
    }
    let mut b = [0u16; 512];
    unsafe { RasGetErrorStringW(c, &mut b) };
    let text = wide(&b);
    Err(if text.is_empty() { format!("The VPN gave error {c}.") } else { text })
}

fn lines() -> R<Vec<(String, HRASCONN)>> {
    let one = size_of::<RASCONNW>() as u32;
    let mut all = vec![RASCONNW { dwSize: one, ..Default::default() }; 16];
    let (mut bytes, mut n) = (one * 16, 0);
    ras(unsafe { RasEnumConnectionsW(Some(all.as_mut_ptr()), &mut bytes, &mut n) })?;
    Ok(all[..n as usize].iter().map(|c| (wide(&{ c.szEntryName }), c.hrasconn)).collect())
}

pub fn vpns() -> R<Vec<Thing>> {
    let one = size_of::<RASENTRYNAMEW>() as u32;
    let mut all = vec![RASENTRYNAMEW { dwSize: one, ..Default::default() }; 64];
    let (mut bytes, mut n) = (one * 64, 0);
    ras(unsafe { RasEnumEntriesW(PCWSTR::null(), PCWSTR::null(), Some(all.as_mut_ptr()), &mut bytes, &mut n) })?;
    let on = lines()?;
    Ok(all[..n as usize]
        .iter()
        .map(|e| wide(&{ e.szEntryName }))
        .map(|name| {
            let up = on.iter().any(|l| l.0 == name);
            thing(&name, &name, if up { "Connected" } else { "Not connected" }, if up { Act::HangUp } else { Act::Dial }).and(if up { Act::None } else { Act::DropVpn })
        })
        .chain([thing("+", "Add a VPN", "Set up in Windows, so other apps see it too", Act::AddVpn)])
        .collect())
}

pub fn dial(name: &str) -> R<()> {
    let mut p = RASDIALPARAMSW { dwSize: size_of::<RASDIALPARAMSW>() as u32, ..Default::default() };
    let mut entry = p.szEntryName;
    for (to, c) in entry.iter_mut().zip(name.encode_utf16()) {
        *to = c;
    }
    p.szEntryName = entry;
    let mut saved = windows::core::BOOL(0);
    let mut line = HRASCONN::default();
    let c = unsafe {
        let _ = RasGetEntryDialParamsW(PCWSTR::null(), &mut p, &mut saved);
        if !saved.as_bool() {
            // Windows' own dialler asks for the name and password.
            return crate::things::start(&system_file("rasphone.exe"), &format!("-d \"{}\"", name.replace('"', "")));
        }
        RasDialW(None, PCWSTR::null(), &p, 0, None, &mut line)
    };
    if c != 0 && line != HRASCONN::default() {
        unsafe { RasHangUpW(line) };
    }
    ras(c)
}

pub fn hang_up(name: &str) -> R<()> {
    let line = lines()?.into_iter().find(|l| l.0 == name).ok_or("It isn't connected.")?;
    ras(unsafe { RasHangUpW(line.1) })
}

pub fn proxy() -> Vec<Thing> {
    let at = reg_text(HKEY_CURRENT_USER, INTERNET, "ProxyServer").unwrap_or_default();
    vec![thing("server", "Proxy server", if at.is_empty() { "None set" } else { &at }, Act::Server)]
}

pub fn set_server(at: &str) -> R<()> {
    let at = at.trim();
    let good = at.is_empty() || at.rsplit_once(':').is_some_and(|(host, port)| !host.is_empty() && !at.contains(char::is_whitespace) && port.parse::<u16>().is_ok());
    if !good {
        return Err("Write it like 192.168.1.10:8080.".into());
    }
    reg_set_text(INTERNET, "ProxyServer", at)?;
    if at.is_empty() {
        reg_set_dword(INTERNET, "ProxyEnable", 0)?;
    }
    internet_changed();
    Ok(())
}

unsafe fn v4(a: &SOCKET_ADDRESS) -> Option<String> {
    let s = a.lpSockaddr;
    if s.is_null() || (*s).sa_family != AF_INET {
        return None;
    }
    let ip = (*s.cast::<SOCKADDR_IN>()).sin_addr.S_un.S_addr;
    Some(std::net::Ipv4Addr::from(ip.to_le_bytes()).to_string())
}

pub fn adapters() -> R<Vec<Thing>> {
    let mut out = vec![];
    unsafe {
        let mut bytes = 64 * 1024;
        let mut b = vec![0u64; bytes as usize / 8];
        let first = b.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        code("GetAdaptersAddresses", WIN32_ERROR(GetAdaptersAddresses(AF_UNSPEC.0 as u32, GAA_FLAG_INCLUDE_GATEWAYS, None, Some(first), &mut bytes)))?;
        let mut at = first;
        while let Some(a) = at.as_ref() {
            at = a.Next;
            if a.OperStatus != IfOperStatusUp || a.IfType == IF_TYPE_SOFTWARE_LOOPBACK {
                continue;
            }
            let (mut ip, mut dns, mut gate) = (vec![], vec![], a.FirstGatewayAddress);
            let mut u = a.FirstUnicastAddress;
            while let Some(x) = u.as_ref() {
                ip.extend(v4(&x.Address));
                u = x.Next;
            }
            let mut d = a.FirstDnsServerAddress;
            while let Some(x) = d.as_ref() {
                dns.extend(v4(&x.Address));
                d = x.Next;
            }
            let mut router = None;
            while let Some(x) = gate.as_ref() {
                router = router.or(v4(&x.Address));
                gate = x.Next;
            }
            let part = |name: &str, v: String| if v.is_empty() { v } else { format!("{name} {v}") };
            let speed = if a.TransmitLinkSpeed == u64::MAX { String::new() } else { format!("{} Mbps", a.TransmitLinkSpeed / 1_000_000) };
            let note = joined(&[&part("IP", ip.join(", ")), &part("DNS", dns.join(", ")), &part("router", router.clone().unwrap_or_default()), &speed]);
            out.push((router.is_none(), thing(&a.AdapterName.to_string().unwrap_or_default(), &a.FriendlyName.to_string().unwrap_or_default(), &note, Act::Dns).and(Act::Ip)));
        }
    }
    out.sort_by_key(|o| o.0);
    Ok(out.into_iter().map(|o| o.1).collect())
}

pub fn printers() -> Vec<Thing> {
    crate::apps::printers().iter().map(|p| thing(p, p, "", Act::Queue).and(Act::DropPrinter)).chain([crate::gear::add_printer()]).collect()
}

fn font_folder() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Microsoft\Windows\Fonts"))
}

fn plain(name: &str) -> &str {
    name.split(" (").next().unwrap_or(name)
}

pub fn fonts() -> Vec<Thing> {
    let mut mine: Vec<Thing> = reg_names(HKEY_CURRENT_USER, FONTS, false).iter().map(|n| thing(n, plain(n), "Added by you", Act::DropFont)).collect();
    mine.sort_by_key(|t| t.name.to_lowercase());
    let mut rest: Vec<String> = reg_names(HKEY_LOCAL_MACHINE, FONTS, false).iter().map(|n| plain(n).to_string()).collect();
    rest.sort_by_key(|n| n.to_lowercase());
    rest.dedup();
    mine.extend(rest.iter().map(|n| thing(n, n, "For everyone on this PC", Act::None)));
    mine.insert(0, thing("", "Add a font", "Only for you, so it needs no admin", Act::AddFont));
    mine
}

pub fn choose_font() -> Option<String> {
    crate::region::choose("Fonts", "*.ttf;*.otf;*.ttc")
}

fn fonts_changed() {
    unsafe { SendMessageTimeoutW(HWND_BROADCAST, WM_FONTCHANGE, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 200, None) };
}

pub fn add_font(file: &str) -> R<()> {
    let from = Path::new(file);
    let (Some(name), Some(stem), Some(dir)) = (from.file_name(), from.file_stem(), font_folder()) else { return Err("That isn't a font file.".into()) };
    let to = dir.join(name);
    if to.exists() {
        return Err("That font is already added.".into());
    }
    std::fs::create_dir_all(&dir).and_then(|_| std::fs::copy(from, &to)).map_err(|e| odd("font", e))?;
    let path = to.to_string_lossy().into_owned();
    if unsafe { AddFontResourceW(&HSTRING::from(&path)) } == 0 {
        let _ = std::fs::remove_file(&to);
        return Err("Windows can't read that font.".into());
    }
    let kind = if from.extension().is_some_and(|e| e.eq_ignore_ascii_case("otf")) { "OpenType" } else { "TrueType" };
    reg_set_text(FONTS, &format!("{} ({kind})", stem.to_string_lossy()), &path)?;
    fonts_changed();
    Ok(())
}

pub fn drop_font(name: &str) -> R<()> {
    let path = reg_text(HKEY_CURRENT_USER, FONTS, name).ok_or("That font is already gone.")?;
    let _ = unsafe { RemoveFontResourceW(&HSTRING::from(&path)) };
    let k = make(FONTS)?;
    code("RegDeleteValue", unsafe { RegDeleteValueW(k.0, &HSTRING::from(name)) })?;
    fonts_changed();
    // An open app can hold on to the file. Without its entry it's no longer a font either way.
    if font_folder().is_some_and(|d| Path::new(&path).starts_with(d)) {
        let _ = std::fs::remove_file(&path);
    }
    Ok(())
}

fn layout_name(id: &str) -> String {
    reg_text(HKEY_LOCAL_MACHINE, &format!(r"{LAYOUTS}\{id}"), "Layout Text").unwrap_or_else(|| id.into())
}

fn loaded() -> Vec<HKL> {
    let n = unsafe { GetKeyboardLayoutList(None) };
    let mut all = vec![HKL::default(); n.max(0) as usize];
    unsafe { GetKeyboardLayoutList(Some(&mut all)) };
    all
}

fn language(id: u16) -> String {
    let mut b = [0u16; 128];
    unsafe { windows::Win32::Globalization::GetLocaleInfoW(id as u32, windows::Win32::Globalization::LOCALE_SLOCALIZEDDISPLAYNAME, Some(&mut b)) };
    wide(&b)
}

// The high word is a layout, or 0xFnnn: the "Layout Id" of a variant.
fn layout_of(h: HKL) -> (u16, String) {
    let v = h.0 as usize as u32;
    let (lang, high) = (v as u16, v >> 16);
    if high & 0xf000 != 0xf000 {
        return (lang, format!("{high:08X}"));
    }
    let want = format!("{:04x}", high & 0xfff);
    let id = reg_names(HKEY_LOCAL_MACHINE, LAYOUTS, true)
        .into_iter()
        .find(|k| reg_text(HKEY_LOCAL_MACHINE, &format!(r"{LAYOUTS}\{k}"), "Layout Id").is_some_and(|i| i.eq_ignore_ascii_case(&want)));
    (lang, id.unwrap_or_else(|| format!("{high:08X}")))
}

pub fn keyboards() -> Vec<Thing> {
    let all = loaded();
    let act = if all.len() > 1 { Act::DropKeys } else { Act::None };
    all.into_iter()
        .map(|h| {
            let (lang, id) = layout_of(h);
            thing(&format!("{lang:04X}:{id}"), &layout_name(&id), &language(lang), act)
        })
        .collect()
}

pub fn layouts() -> Vec<Thing> {
    let Some(lang) = loaded().first().map(|h| layout_of(*h).0) else { return vec![] };
    let have = keyboards();
    let mut out: Vec<Thing> = reg_names(HKEY_LOCAL_MACHINE, LAYOUTS, true)
        .iter()
        .map(|id| thing(&format!("{lang:04X}:{}", id.to_uppercase()), &layout_name(id), "", Act::AddKeys))
        .filter(|t| !have.iter().any(|h| h.id.eq_ignore_ascii_case(&t.id)))
        .collect();
    out.sort_by_key(|t| t.name.to_lowercase());
    out
}

#[link(name = "input", kind = "raw-dylib")]
unsafe extern "system" {
    fn InstallLayoutOrTip(what: PCWSTR, flags: u32) -> windows::core::BOOL;
}

pub fn keys(id: &str, add: bool) -> R<()> {
    const REMOVE: u32 = 1;
    if !add && loaded().len() < 2 {
        return Err("It's the only keyboard you have.".into());
    }
    let done = unsafe { InstallLayoutOrTip(PCWSTR(HSTRING::from(id).as_ptr()), if add { 0 } else { REMOVE }) };
    if done.as_bool() {
        Ok(())
    } else {
        Err("Windows didn't change the keyboards.".into())
    }
}

fn weigh(dir: &Path) -> u64 {
    let mut left = vec![dir.to_path_buf()];
    let mut sum = 0;
    while let Some(d) = left.pop() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            // Links would count things twice, and cloud files aren't really here.
            let Ok(m) = e.metadata() else { continue };
            let flags = std::os::windows::fs::MetadataExt::file_attributes(&m);
            if flags & 0x400 != 0 || flags & 0x40_1000 != 0 {
                continue;
            }
            if m.is_dir() {
                left.push(e.path());
            } else {
                sum += m.len();
            }
        }
    }
    sum
}

pub fn space() -> Vec<Thing> {
    let ids = [
        (FOLDERID_Downloads, "Downloads"),
        (FOLDERID_Documents, "Documents"),
        (FOLDERID_Desktop, "Desktop"),
        (FOLDERID_Pictures, "Pictures"),
        (FOLDERID_Videos, "Videos"),
        (FOLDERID_Music, "Music"),
        (FOLDERID_LocalAppData, "App data"),
        (FOLDERID_ProgramFiles, "Programs"),
        (FOLDERID_ProgramFilesX86, "Programs (32-bit)"),
    ];
    let jobs: Vec<_> = ids
        .into_iter()
        .filter_map(|(id, name)| unsafe {
            let p = SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None).ok()?;
            let path = p.to_string().ok();
            windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
            Some((path?, name))
        })
        .map(|(path, name)| std::thread::spawn(move || (weigh(Path::new(&path)), path, name)))
        .collect();
    let mut all: Vec<_> = jobs.into_iter().filter_map(|j| j.join().ok()).collect();
    all.sort_by_key(|a| std::cmp::Reverse(a.0));
    let mut out: Vec<Thing> = all.iter().map(|(n, path, name)| thing(path, name, &size(*n), Act::Explore)).collect();
    let mut bin = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    if unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut bin) }.is_ok() {
        let n = bin.i64NumItems;
        let note = if n == 0 { "Empty".into() } else { format!("{}, {n} items", size(bin.i64Size as u64)) };
        out.insert(0, thing("bin", "Recycle Bin", &note, if n == 0 { Act::None } else { Act::EmptyBin }));
    }
    out
}

pub fn empty_bin() -> R<()> {
    unsafe { SHEmptyRecycleBinW(None, PCWSTR::null(), SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND) }.map_err(wes("Recycle Bin"))
}
