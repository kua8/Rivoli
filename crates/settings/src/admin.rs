use crate::things::{Act, Thing};
use crate::win::*;
use crate::{kind, on_off_text, one, switch, Control, Kind, Spot};
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicIsize, Ordering};
use windows::core::{w, IUnknown, Interface, BSTR, GUID, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::NetworkManagement::IpHelper::{
    ConvertInterfaceGuidToLuid, ConvertInterfaceLuidToIndex, SetInterfaceDnsSettings, DNS_INTERFACE_SETTINGS, DNS_INTERFACE_SETTINGS_VERSION1, DNS_SETTING_NAMESERVER,
};
use windows::Win32::NetworkManagement::WindowsFirewall::{INetFwPolicy2, NetFwPolicy2, NET_FW_PROFILE2_ALL};
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime};
use windows::Win32::System::UpdateAgent::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Wmi::*;
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::{BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, IsWindow, SetForegroundWindow, SW_HIDE};

pub const FLAG: &str = "--admin";
const UPDATE: &str = r"SOFTWARE\Microsoft\WindowsUpdate\UX\Settings";
const UNLOCK: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock";
const TERMINAL: &str = r"SYSTEM\CurrentControlSet\Control\Terminal Server";
const FILES: &str = r"SYSTEM\CurrentControlSet\Control\FileSystem";
const CLOCK: &str = r"SYSTEM\CurrentControlSet\Services\W32Time\Parameters";
const ZONE: &str = r"SYSTEM\CurrentControlSet\Services\tzautoupdate";
const RUN: [(&str, &str, &str); 2] = [
    ("run", r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run", r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"),
    ("run32", r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run", r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32"),
];
const DATA: &str = r"SOFTWARE\Policies\Microsoft\Windows\DataCollection";
const SYSTEM: &str = r"SOFTWARE\Policies\Microsoft\Windows\System";
const SHARE: &str = r"SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization";
const SHARED: [(&str, &str); 4] = [("", "Windows decides"), ("0", "Microsoft only"), ("1", "PCs in your network too"), ("3", "PCs on the internet too")];
const FIXES: &str = r"SOFTWARE\Microsoft\WindowsMitigation";
const FIXING: [(&str, &str); 5] = [("", "Windows decides"), ("1", "Never fix it by itself"), ("2", "Ask first"), ("3", "Fix it, then tell you"), ("4", "Fix it quietly")];
const DAY: u64 = 24 * 3600 * 10_000_000;
const RESTART: i32 = 3010;
const NEEDS_TERMS: i32 = -2145124318;

fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<String> {
    if !s.is_ascii() || !s.len().is_multiple_of(2) {
        return None;
    }
    let bytes = (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect::<Option<Vec<u8>>>()?;
    String::from_utf8(bytes).ok()
}

static WINDOW: AtomicIsize = AtomicIsize::new(0);

pub fn belongs_to(window: isize) {
    WINDOW.store(window, Ordering::Relaxed);
}

// The prompt lives on another desktop, and Windows often forgets who was in front before it.
pub fn to_front(window: HWND) -> bool {
    unsafe {
        if window.is_invalid() || !IsWindow(Some(window)).as_bool() {
            return false;
        }
        for _ in 0..12 {
            if GetForegroundWindow() == window {
                return true;
            }
            if !SetForegroundWindow(window).as_bool() || GetForegroundWindow() != window {
                let (me, other) = (GetCurrentThreadId(), GetWindowThreadProcessId(GetForegroundWindow(), None));
                let tied = other != 0 && other != me && AttachThreadInput(me, other, true).as_bool();
                let _ = BringWindowToTop(window);
                let _ = SetForegroundWindow(window);
                if tied {
                    let _ = AttachThreadInput(me, other, false);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        GetForegroundWindow() == window
    }
}

// Runs one job in a second copy of Rivoli, behind the Windows admin prompt.
pub fn ask(job: &str, part: &str, value: &str) -> R<String> {
    if !allowed(job, part, value) {
        return Err("That value can't be used here.".into());
    }
    let exe = std::env::current_exe().map_err(|e| odd("exe", e))?;
    let window = HWND(WINDOW.load(Ordering::Relaxed) as _);
    let (file, args) = (HSTRING::from(exe.as_os_str()), HSTRING::from(format!("{FLAG} {job} x{} x{} {}", hex(part), hex(value), window.0 as usize)));
    let code = unsafe {
        let mut x = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            hwnd: window,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: PCWSTR(args.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        let asked = ShellExecuteExW(&mut x);
        to_front(window);
        if let Err(e) = asked {
            let no = e.code() == ERROR_CANCELLED.to_hresult();
            return Err(if no { "You said no to the Windows prompt.".into() } else { wes("prompt")(e) });
        }
        WaitForSingleObject(x.hProcess, INFINITE);
        let mut code = 1;
        let _ = GetExitCodeProcess(x.hProcess, &mut code);
        let _ = CloseHandle(x.hProcess);
        code as i32
    };
    match code {
        0 => Ok(String::new()),
        RESTART => Ok("Restart your PC to finish.".into()),
        NEEDS_TERMS => Err("This one has terms to accept first. Install it on the Windows page.".into()),
        c => Err(wes(job)(windows::core::Error::from_hresult(if c > 0 { WIN32_ERROR(c as u32).to_hresult() } else { windows::core::HRESULT(c) }))),
    }
}

pub fn run(args: &[String]) -> i32 {
    let [job, part, value, window] = args else { return ERROR_INVALID_PARAMETER.0 as i32 };
    let (Some(part), Some(value)) = (part.strip_prefix('x').and_then(unhex), value.strip_prefix('x').and_then(unhex)) else { return ERROR_INVALID_PARAMETER.0 as i32 };
    if !allowed(job, &part, &value) {
        return ERROR_INVALID_PARAMETER.0 as i32;
    }
    // Windows lets this copy pass the front on, because the prompt just started it.
    to_front(HWND(window.parse::<usize>().unwrap_or(0) as _));
    crate::start_thread();
    match work(job, &part, &value) {
        Ok(restart) => {
            if restart {
                RESTART
            } else {
                0
            }
        }
        Err(e) => match e.code().0 {
            0 => 1,
            c => c,
        },
    }
}

fn hours(v: &str) -> Option<(u32, u32)> {
    let (a, b) = v.split_once('-')?;
    let (a, b): (u32, u32) = (a.parse().ok()?, b.parse().ok()?);
    let long = (b + 24).checked_sub(a)? % 24;
    (a < 24 && b < 24 && (1..=18).contains(&long)).then_some((a, b))
}

fn servers(v: &str) -> Option<Vec<Ipv4Addr>> {
    let all = v.split([',', ' ']).filter(|s| !s.is_empty()).map(|s| s.parse().ok()).collect::<Option<Vec<Ipv4Addr>>>()?;
    (all.len() <= 4).then_some(all)
}

fn address(v: &str) -> Option<(Ipv4Addr, Ipv4Addr, Option<Ipv4Addr>)> {
    let (ip, router) = v.split_once(',').map_or((v, None), |(a, b)| (a, Some(b)));
    let (ip, bits) = ip.trim().split_once('/')?;
    let (ip, bits): (Ipv4Addr, u32) = (ip.parse().ok()?, bits.parse().ok()?);
    let router = match router {
        Some(r) => Some(r.trim().parse::<Ipv4Addr>().ok()?),
        None => None,
    };
    if !(8..=30).contains(&bits) || ip.is_loopback() || ip.is_multicast() || ip.is_unspecified() || ip.is_broadcast() {
        return None;
    }
    let mask = u32::MAX << (32 - bits);
    let host = ip.to_bits() & !mask;
    let near = router.is_none_or(|r| r.to_bits() & mask == ip.to_bits() & mask && r != ip);
    (near && host != 0 && host != !mask).then_some((ip, Ipv4Addr::from_bits(mask), router))
}

fn moment(v: &str) -> Option<SYSTEMTIME> {
    let (d, t) = v.split_once(' ')?;
    let (h, m) = t.split_once(':')?;
    let (h, m): (u16, u16) = (h.parse().ok()?, m.parse().ok()?);
    let day = date(ticks_of(d)?);
    (h < 24 && m < 60 && (2020..2100).contains(&day.wYear)).then_some(SYSTEMTIME { wHour: h, wMinute: m, ..day })
}

fn guid(s: &str) -> Option<GUID> {
    let bare = s.trim_start_matches('{').trim_end_matches('}');
    let good = bare.len() == 36 && bare.bytes().enumerate().all(|(i, b)| if [8, 13, 18, 23].contains(&i) { b == b'-' } else { b.is_ascii_hexdigit() });
    good.then(|| GUID::from_u128(u128::from_str_radix(&bare.replace('-', ""), 16).unwrap_or(0)))
}

fn good_name(v: &str) -> bool {
    (1..=15).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') && !v.starts_with('-') && !v.ends_with('-') && !v.bytes().all(|b| b.is_ascii_digit())
}

fn good_feature(v: &str) -> bool {
    (1..=120).contains(&v.len()) && !v.starts_with('-') && v.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

fn allowed(job: &str, part: &str, value: &str) -> bool {
    let flag = value == "on" || value == "off";
    match job {
        "optional_data" | "ask_feedback" | "activity" | "update_early" | "update_metered" | "update_notify" | "dev_mode" | "long_paths" | "remote_desktop" | "auto_time"
        | "auto_zone" => part.is_empty() && flag,
        "startup_all" => flag && startup_place(part).is_some(),
        "pause_updates" => part.is_empty() && (value.is_empty() || until(value).is_some()),
        "active_hours" => part.is_empty() && hours(value).is_some(),
        "fix_network" => part.is_empty() && value.is_empty(),
        "share_updates" => part.is_empty() && matches!(value, "" | "0" | "1" | "3"),
        "fixes" => part.is_empty() && FIXING.iter().any(|f| f.0 == value),
        "wake_lock" => part.is_empty() && flag,
        "sync_time" => part.is_empty() && value.is_empty(),
        "rename" => part.is_empty() && good_name(value),
        "set_clock" => part.is_empty() && moment(value).is_some(),
        "ip" => guid(part).is_some() && (value.is_empty() || address(value).is_some()),
        "card" => guid(part).is_some() && crate::gear::card_name(part).is_some() && flag,
        "camera" => flag && !part.contains('"') && crate::gear::cameras().is_ok_and(|all| all.iter().any(|c| c.id == part)),
        "dns" => guid(part).is_some() && servers(value).is_some(),
        "install" => guid(part).is_some() && value.is_empty(),
        "feature" => good_feature(part) && flag,
        _ => false,
    }
}

type W<T> = windows::core::Result<T>;

fn key(path: &str) -> W<Key> {
    let mut k = HKEY::default();
    unsafe { RegCreateKeyExW(HKEY_LOCAL_MACHINE, &HSTRING::from(path), None, None, REG_OPTION_NON_VOLATILE, KEY_SET_VALUE | KEY_WOW64_64KEY, None, &mut k, None) }.ok()?;
    Ok(Key(k))
}

fn put(path: &str, name: &str, kind: REG_VALUE_TYPE, b: &[u8]) -> W<()> {
    unsafe { RegSetValueExW(key(path)?.0, &HSTRING::from(name), None, kind, Some(b)) }.ok()
}

fn put_number(path: &str, name: &str, v: u32) -> W<()> {
    put(path, name, REG_DWORD, &v.to_le_bytes())
}

// Microsoft's documented policies. Without one, Windows decides by itself again.
fn policy(path: &str, name: &str, v: Option<u32>) -> W<()> {
    if let Some(v) = v {
        return put_number(path, name, v);
    }
    let c = unsafe { RegDeleteValueW(key(path)?.0, &HSTRING::from(name)) };
    if c == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        c.ok()
    }
}

fn put_text(path: &str, name: &str, v: &str) -> W<()> {
    put(path, name, REG_SZ, &v.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<u8>>())
}

fn failed(c: u32) -> windows::core::Error {
    windows::core::Error::from_hresult(WIN32_ERROR(c).to_hresult())
}

// The path is asked from Windows, because the environment belongs to whoever started us.
fn tool(name: &str, args: &[&str]) -> W<u32> {
    use std::os::windows::process::CommandExt;
    let done = std::process::Command::new(system_file(name)).args(args).current_dir(system_file("")).creation_flags(CREATE_NO_WINDOW.0).status();
    Ok(done.map_err(|_| failed(ERROR_FILE_NOT_FOUND.0))?.code().unwrap_or(1) as u32)
}

// These tools only say that something failed, not what.
fn done(c: u32) -> W<()> {
    if c == 0 {
        Ok(())
    } else {
        Err(failed(ERROR_GEN_FAILURE.0))
    }
}

fn work(job: &str, part: &str, v: &str) -> W<bool> {
    let on = v == "on";
    match job {
        "fix_network" => {
            let run = |args: &[&str]| crate::gear::quietly("netsh.exe", args).unwrap_or(false);
            // "int ip reset" says it failed when one protected key stays, and works all the same.
            let done = run(&["winsock", "reset"]);
            run(&["int", "ip", "reset"]);
            return if done { Ok(true) } else { Err(failed(ERROR_ACCESS_DENIED.0)) };
        }
        "wake_lock" => crate::last::ask_after_sleep(on).map_err(|_| failed(ERROR_ACCESS_DENIED.0))?,
        "optional_data" => policy(DATA, "AllowTelemetry", (!on).then_some(1))?,
        "ask_feedback" => policy(DATA, "DoNotShowFeedbackNotifications", (!on).then_some(1))?,
        "activity" => {
            policy(SYSTEM, "PublishUserActivities", (!on).then_some(0))?;
            policy(SYSTEM, "UploadUserActivities", (!on).then_some(0))?;
        }
        "share_updates" => policy(SHARE, "DODownloadMode", v.parse().ok())?,
        "fixes" => policy(FIXES, "UserPreference", v.parse().ok())?,
        "update_early" => put_number(UPDATE, "IsContinuousInnovationOptedIn", on as u32)?,
        "update_metered" => put_number(UPDATE, "AllowAutoWindowsUpdateDownloadOverMeteredNetwork", on as u32)?,
        "update_notify" => put_number(UPDATE, "RestartNotificationsAllowed2", on as u32)?,
        "ip" => {
            let mut luid = Default::default();
            let mut index = 0;
            unsafe {
                ConvertInterfaceGuidToLuid(&guid(part).ok_or_else(|| failed(ERROR_INVALID_PARAMETER.0))?, &mut luid).ok()?;
                ConvertInterfaceLuidToIndex(&luid, &mut index).ok()?;
            }
            let index = index.to_string();
            let mut args = vec!["interface".to_string(), "ipv4".into(), "set".into(), "address".into(), index];
            match address(v) {
                Some((ip, mask, router)) => args.extend(["static".into(), ip.to_string(), mask.to_string()].into_iter().chain(router.map(|r| r.to_string()))),
                None => args.push("dhcp".into()),
            }
            done(tool("netsh.exe", &args.iter().map(String::as_str).collect::<Vec<_>>())?)?;
        }
        "card" => {
            let name = crate::gear::card_name(part).ok_or_else(|| failed(ERROR_NOT_FOUND.0))?;
            done(tool("netsh.exe", &["interface", "set", "interface", &format!("name={name}"), if on { "admin=enabled" } else { "admin=disabled" }])?)?;
        }
        "camera" => match tool("pnputil.exe", &[if on { "/enable-device" } else { "/disable-device" }, part])? as i32 {
            RESTART => return Ok(true),
            c => done(c as u32)?,
        },
        "dev_mode" => put_number(UNLOCK, "AllowDevelopmentWithoutDevLicense", on as u32)?,
        "long_paths" => put_number(FILES, "LongPathsEnabled", on as u32)?,
        "remote_desktop" => unsafe {
            let wall: INetFwPolicy2 = CoCreateInstance(&NetFwPolicy2, None, CLSCTX_ALL)?;
            wall.EnableRuleGroup(NET_FW_PROFILE2_ALL.0, &BSTR::from("@FirewallAPI.dll,-28752"), VARIANT_BOOL::from(on))?;
            put_number(TERMINAL, "fDenyTSConnections", !on as u32)?;
        },
        "auto_time" => {
            put_text(CLOCK, "Type", if on { "NTP" } else { "NoSync" })?;
            tool("w32tm.exe", &["/config", "/update"])?;
        }
        "auto_zone" => put_number(ZONE, "Start", if on { 3 } else { 4 })?,
        "sync_time" => match tool("w32tm.exe", &["/resync"])? {
            0 => {}
            c => return Err(windows::core::Error::from_hresult(windows::core::HRESULT(c as i32))),
        },
        "active_hours" => {
            let (a, b) = hours(v).ok_or_else(|| failed(ERROR_INVALID_PARAMETER.0))?;
            put_number(UPDATE, "ActiveHoursStart", a)?;
            put_number(UPDATE, "ActiveHoursEnd", b)?;
        }
        "pause_updates" => pause(v)?,
        "startup_all" => {
            let (ok, name) = startup_place(part).ok_or_else(|| failed(ERROR_INVALID_PARAMETER.0))?;
            put(ok, name, REG_BINARY, &approval(on))?;
        }
        "rename" => {
            unsafe { SetComputerNameExW(ComputerNamePhysicalDnsHostname, &HSTRING::from(v)) }?;
            return Ok(true);
        }
        "set_clock" => {
            let t = moment(v).ok_or_else(|| failed(ERROR_INVALID_PARAMETER.0))?;
            // Windows wants it twice, because summer time is worked out from the old date the first time.
            unsafe {
                SetLocalTime(&t)?;
                SetLocalTime(&t)?;
            }
        }
        "dns" => dns(part, v)?,
        "install" => return install(part),
        "feature" => {
            let what = format!("/FeatureName:{part}");
            let c = if on {
                tool("dism.exe", &["/Online", "/Enable-Feature", &what, "/All", "/NoRestart", "/Quiet"])?
            } else {
                tool("dism.exe", &["/Online", "/Disable-Feature", &what, "/NoRestart", "/Quiet"])?
            };
            match c as i32 {
                0 => {}
                RESTART => return Ok(true),
                c => return Err(windows::core::Error::from_hresult(if c > 0 { WIN32_ERROR(c as u32).to_hresult() } else { windows::core::HRESULT(c) })),
            }
        }
        _ => return Err(failed(ERROR_INVALID_PARAMETER.0)),
    }
    Ok(false)
}

fn dns(adapter: &str, v: &str) -> W<()> {
    let bad = || failed(ERROR_INVALID_PARAMETER.0);
    let all: Vec<String> = servers(v).ok_or_else(bad)?.iter().map(|a| a.to_string()).collect();
    let mut text: Vec<u16> = all.join(",").encode_utf16().chain([0]).collect();
    let set = DNS_INTERFACE_SETTINGS { Version: DNS_INTERFACE_SETTINGS_VERSION1, Flags: DNS_SETTING_NAMESERVER as u64, NameServer: PWSTR(text.as_mut_ptr()), ..Default::default() };
    unsafe { SetInterfaceDnsSettings(guid(adapter).ok_or_else(bad)?, &set) }.ok()
}

fn install(id: &str) -> W<bool> {
    unsafe {
        let s: IUpdateSession = CoCreateInstance(&UpdateSession, None, CLSCTX_ALL)?;
        let id = id.trim_matches(['{', '}']);
        let found = s.CreateUpdateSearcher()?.Search(&BSTR::from(format!("UpdateID='{id}'")))?.Updates()?;
        if found.Count()? == 0 {
            return Err(failed(ERROR_NOT_FOUND.0));
        }
        if !found.get_Item(0)?.EulaAccepted()?.as_bool() {
            return Err(windows::core::Error::from_hresult(windows::core::HRESULT(NEEDS_TERMS)));
        }
        let fine = |r: OperationResultCode, h: i32| {
            if r == orcSucceeded || r == orcSucceededWithErrors {
                Ok(())
            } else {
                Err(windows::core::Error::from_hresult(windows::core::HRESULT(if h == 0 { -1 } else { h })))
            }
        };
        let d = s.CreateUpdateDownloader()?;
        d.SetUpdates(&found)?;
        let r = d.Download()?;
        fine(r.ResultCode()?, r.HResult()?)?;
        let i = s.CreateUpdateInstaller()?;
        i.SetUpdates(&found)?;
        let r = i.Install()?;
        fine(r.ResultCode()?, r.HResult()?)?;
        Ok(r.RebootRequired()?.as_bool())
    }
}

fn ticks() -> u64 {
    let t = unsafe { GetSystemTimeAsFileTime() };
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}

fn date(ticks: u64) -> SYSTEMTIME {
    let (f, mut s) = (FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 }, SYSTEMTIME::default());
    let _ = unsafe { FileTimeToSystemTime(&f, &mut s) };
    s
}

fn day(ticks: u64) -> String {
    let d = date(ticks);
    format!("{:04}-{:02}-{:02}", d.wYear, d.wMonth, d.wDay)
}

fn ticks_of(v: &str) -> Option<u64> {
    let mut n = v.split('-').map(|x| x.parse::<u16>().ok());
    let s = SYSTEMTIME { wYear: n.next()??, wMonth: n.next()??, wDay: n.next()??, ..Default::default() };
    let mut f = FILETIME::default();
    if n.next().is_some() {
        return None;
    }
    unsafe { SystemTimeToFileTime(&s, &mut f) }.ok()?;
    Some((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64)
}

// Windows allows five weeks at most.
fn until(v: &str) -> Option<u64> {
    let (now, end) = (ticks(), ticks_of(v)? + ticks() % DAY);
    (end > now && end <= now + 35 * DAY + DAY / 2).then_some(end)
}

fn stamp(ticks: u64) -> String {
    let d = date(ticks);
    format!("{}T{:02}:{:02}:{:02}Z", day(ticks), d.wHour, d.wMinute, d.wSecond)
}

const PAUSED: [(&str, &str); 3] = [
    ("PauseUpdatesStartTime", "PauseUpdatesExpiryTime"),
    ("PauseFeatureUpdatesStartTime", "PauseFeatureUpdatesEndTime"),
    ("PauseQualityUpdatesStartTime", "PauseQualityUpdatesEndTime"),
];

fn pause(v: &str) -> W<()> {
    if v.is_empty() {
        let k = key(UPDATE)?;
        for name in PAUSED.iter().flat_map(|p| [p.0, p.1]) {
            let c = unsafe { RegDeleteValueW(k.0, &HSTRING::from(name)) };
            if c != ERROR_FILE_NOT_FOUND {
                c.ok()?;
            }
        }
        return Ok(());
    }
    let end = until(v).ok_or_else(|| failed(ERROR_INVALID_PARAMETER.0))?;
    for (from, to) in PAUSED {
        put_text(UPDATE, from, &stamp(ticks()))?;
        put_text(UPDATE, to, &stamp(end))?;
    }
    Ok(())
}

fn number(path: &str, name: &str) -> Option<u32> {
    let b = reg_bytes(HKEY_LOCAL_MACHINE, path, name)?;
    Some(u32::from_le_bytes(b.get(..4)?.try_into().ok()?))
}

fn paused() -> String {
    let end = reg_text(HKEY_LOCAL_MACHINE, UPDATE, "PauseUpdatesExpiryTime").unwrap_or_default();
    let day = end.split('T').next().unwrap_or_default();
    if until(day).is_some() {
        day.into()
    } else {
        String::new()
    }
}

fn show_pause(v: &str) -> String {
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    match ticks_of(v).map(date) {
        Some(d) => format!("Until {} {}", d.wDay, MONTHS[(d.wMonth as usize).clamp(1, 12) - 1]),
        None => "Not paused".into(),
    }
}

fn pick_pause(_: &str, v: &str) -> Control {
    let mut all = vec![String::new()];
    all.extend((1..=5).map(|w| day(ticks() + w * 7 * DAY)));
    if !all.iter().any(|a| a == v) {
        all.push(v.into());
    }
    Control::Pick(all.into_iter().map(|d| (d.clone(), show_pause(&d))).collect())
}

fn show_hours(v: &str) -> String {
    hours(v).map_or(v.into(), |(a, b)| format!("{a:02}:00 to {b:02}:00"))
}

fn pick_hours(_: &str, v: &str) -> Control {
    let mut all: Vec<String> = ["6-23", "7-1", "8-17", "8-2", "9-0", "10-4", "12-6", "18-12"].map(String::from).into();
    if !all.iter().any(|a| a == v) {
        all.insert(0, v.into());
    }
    Control::Pick(all.into_iter().map(|h| (h.clone(), show_hours(&h))).collect())
}

fn startup_place(part: &str) -> Option<(&'static str, &str)> {
    let (which, name) = part.split_once(':')?;
    let (_, run, ok) = RUN.iter().find(|r| r.0 == which)?;
    reg_names(HKEY_LOCAL_MACHINE, run, false).iter().any(|n| n == name && !n.is_empty()).then_some((*ok, name))
}

fn startup_read() -> R<Vec<Spot>> {
    let mut out = vec![];
    for (which, run, ok) in RUN {
        for n in reg_names(HKEY_LOCAL_MACHINE, run, false).into_iter().filter(|n| !n.is_empty()) {
            let on = reg_bytes(HKEY_LOCAL_MACHINE, ok, &n).and_then(|b| b.first().copied()).is_none_or(|b| b & 1 == 0);
            out.push(Spot { part: format!("{which}:{n}"), place: crate::apps::nice(&n), value: on_off(on) });
        }
    }
    out.sort_by_key(|s| s.place.to_lowercase());
    Ok(out)
}

pub fn approval(on: bool) -> [u8; 12] {
    let mut b = [0u8; 12];
    b[0] = if on { 2 } else { 3 };
    if !on {
        b[4..].copy_from_slice(&ticks().to_le_bytes());
    }
    b
}

macro_rules! guarded {
    ($id:literal, $name:literal, $words:literal, $link:literal, $read:expr, $show:expr, $control:expr) => {
        Kind { admin: true, ..kind!($id, $name, $words, $link, $read, |p, v| ask($id, p, v).map(drop), $show, $control) }
    };
}

pub const KINDS: &[Kind] = &[
    guarded!("pause_updates", "Pause updates", "stop windows update weeks", "ms-settings:windowsupdate", || one(paused()), show_pause, pick_pause),
    guarded!(
        "active_hours",
        "Active hours",
        "restart windows update time",
        "ms-settings:windowsupdate-options",
        || match (number(UPDATE, "ActiveHoursStart"), number(UPDATE, "ActiveHoursEnd")) {
            (Some(a), Some(b)) => one(format!("{a}-{b}")),
            _ => Ok(vec![]),
        },
        show_hours,
        pick_hours
    ),
    guarded!(
        "update_early",
        "Get new features first",
        "windows update early latest",
        "ms-settings:windowsupdate",
        || one(on_off(number(UPDATE, "IsContinuousInnovationOptedIn") == Some(1))),
        on_off_text,
        switch
    ),
    guarded!(
        "update_metered",
        "Update on limited connections",
        "windows update metered data hotspot",
        "ms-settings:windowsupdate-options",
        || one(on_off(number(UPDATE, "AllowAutoWindowsUpdateDownloadOverMeteredNetwork") == Some(1))),
        on_off_text,
        switch
    ),
    guarded!(
        "update_notify",
        "Tell me when a restart is needed",
        "windows update notification",
        "ms-settings:windowsupdate-options",
        || one(on_off(number(UPDATE, "RestartNotificationsAllowed2") == Some(1))),
        on_off_text,
        switch
    ),
    guarded!(
        "remote_desktop",
        "Remote Desktop",
        "rdp control remote",
        "ms-settings:remotedesktop",
        || one(on_off(number(TERMINAL, "fDenyTSConnections") == Some(0))),
        on_off_text,
        switch
    ),
    guarded!(
        "dev_mode",
        "Developer mode",
        "sideload apps programming",
        "ms-settings:developers",
        || one(on_off(number(UNLOCK, "AllowDevelopmentWithoutDevLicense") == Some(1))),
        on_off_text,
        switch
    ),
    guarded!(
        "long_paths",
        "Long file paths",
        "260 characters developer",
        "ms-settings:developers",
        || one(on_off(number(FILES, "LongPathsEnabled") == Some(1))),
        on_off_text,
        switch
    ),
    guarded!(
        "auto_time",
        "Set the time by itself",
        "clock sync automatic internet",
        "ms-settings:dateandtime",
        || one(on_off(reg_text(HKEY_LOCAL_MACHINE, CLOCK, "Type").is_some_and(|t| t != "NoSync"))),
        on_off_text,
        switch
    ),
    guarded!(
        "auto_zone",
        "Set the time zone by itself",
        "clock automatic location travel",
        "ms-settings:dateandtime",
        || one(on_off(number(ZONE, "Start") == Some(3))),
        on_off_text,
        switch
    ),
    guarded!(
        "wake_lock",
        "Ask for your PIN after sleep",
        "sign in password wake lock require",
        "ms-settings:signinoptions",
        || one(on_off(crate::last::asks_after_sleep()?)),
        on_off_text,
        switch
    ),
    guarded!(
        "optional_data",
        "Send optional diagnostic data",
        "telemetry privacy microsoft",
        "ms-settings:privacy-feedback",
        || one(on_off(number(DATA, "AllowTelemetry").is_none_or(|v| v > 1))),
        on_off_text,
        switch
    ),
    guarded!(
        "ask_feedback",
        "Let Windows ask for feedback",
        "telemetry survey notification",
        "ms-settings:privacy-feedback",
        || one(on_off(number(DATA, "DoNotShowFeedbackNotifications") != Some(1))),
        on_off_text,
        switch
    ),
    guarded!(
        "activity",
        "Activity history",
        "privacy timeline what you did",
        "ms-settings:privacy-activityhistory",
        || one(on_off(number(SYSTEM, "PublishUserActivities") != Some(0))),
        on_off_text,
        switch
    ),
    guarded!(
        "share_updates",
        "Where updates come from",
        "delivery optimization bandwidth download upload peer",
        "ms-settings:delivery-optimization",
        || one(number(SHARE, "DODownloadMode").map(|v| v.to_string()).unwrap_or_default()),
        |v| SHARED.iter().find(|s| s.0 == v).map_or(format!("Mode {v}"), |s| s.1.into()),
        |_, _| Control::Pick(SHARED.iter().map(|s| (s.0.into(), s.1.into())).collect())
    ),
    guarded!(
        "fixes",
        "When Windows finds a problem",
        "troubleshoot fix repair automatic",
        "ms-settings:troubleshoot",
        || one(number(FIXES, "UserPreference").map(|v| v.to_string()).unwrap_or_default()),
        |v| FIXING.iter().find(|s| s.0 == v).map_or(format!("Mode {v}"), |s| s.1.into()),
        |_, _| Control::Pick(FIXING.iter().map(|s| (s.0.into(), s.1.into())).collect())
    ),
    guarded!("startup_all", "Startup apps for everyone", "boot login autostart", "ms-settings:startupapps", startup_read, on_off_text, switch),
];

pub fn pc_name() -> Vec<Thing> {
    let next = r"SYSTEM\CurrentControlSet\Control\ComputerName\ComputerName";
    let now = r"SYSTEM\CurrentControlSet\Control\ComputerName\ActiveComputerName";
    let read = |p| reg_text(HKEY_LOCAL_MACHINE, p, "ComputerName").unwrap_or_default();
    let (now, next) = (read(now), read(next));
    let note = if now == next { now.clone() } else { format!("{now}, {next} after a restart") };
    vec![Thing { id: now, name: "Name".into(), note, act: Act::Rename, also: Act::None, signal: None }]
}

pub fn clock() -> Vec<Thing> {
    let auto = reg_text(HKEY_LOCAL_MACHINE, CLOCK, "Type").is_some_and(|t| t != "NoSync");
    let note = "Windows asks for admin rights first";
    if auto {
        vec![Thing { id: "now".into(), name: "Sync the clock now".into(), note: note.into(), act: Act::SyncTime, also: Act::None, signal: None }]
    } else {
        vec![Thing { id: "set".into(), name: "Set the clock by hand".into(), note: note.into(), act: Act::SetClock, also: Act::None, signal: None }]
    }
}

// Set on the interface itself: a cast to IUnknown would be another proxy, and WMI then refuses.
fn trust(on: &impl Interface) -> R<()> {
    let raw = on.as_raw();
    let on = unsafe { IUnknown::from_raw_borrowed(&raw) };
    unsafe { CoSetProxyBlanket(on, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, None, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE) }.map_err(wes("Windows"))
}

pub fn rows<const N: usize>(query: &str, names: [&str; N]) -> R<Vec<[String; N]>> {
    let mut out = vec![];
    unsafe {
        let l: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).map_err(wes("Windows"))?;
        let none = BSTR::new();
        let s = l.ConnectServer(&BSTR::from(r"ROOT\CIMV2"), &none, &none, &none, 0, &none, None).map_err(wes("Windows"))?;
        trust(&s)?;
        let all = s.ExecQuery(&BSTR::from("WQL"), &BSTR::from(query), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None).map_err(wes("Windows"))?;
        trust(&all)?;
        loop {
            let (mut one, mut n) = ([None], 0);
            all.Next(WBEM_INFINITE, &mut one, &mut n).ok().map_err(wes("Windows"))?;
            let Some(o) = one[0].take().filter(|_| n == 1) else { return Ok(out) };
            out.push(names.map(|name| {
                let mut v = VARIANT::default();
                let got = o.Get(&HSTRING::from(name), 0, &mut v, None, None);
                got.ok().and_then(|_| BSTR::try_from(&v).ok()).map(|b| b.to_string()).unwrap_or_default()
            }));
        }
    }
}

pub fn features() -> R<Vec<Thing>> {
    let all = rows("SELECT Name, Caption, InstallState FROM Win32_OptionalFeature", ["Name", "Caption", "InstallState"])?;
    let line = |[id, caption, state]: [String; 3]| {
        let on = state == "1";
        let name = if caption.is_empty() { id.clone() } else { caption };
        Thing { id, name, note: if on { "On" } else { "Off" }.into(), act: if on { Act::FeatureOff } else { Act::FeatureOn }, also: Act::None, signal: None }
    };
    let mut out: Vec<Thing> = all.into_iter().filter(|r| good_feature(&r[0])).map(line).collect();
    out.sort_by_key(|t| (t.act == Act::FeatureOn, t.name.to_lowercase()));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_jobs_with_good_values_pass() {
        let id = "{E2B3C97F-6AE1-41AC-817A-F6F92166D7DD}";
        let soon = day(ticks() + 7 * DAY);
        for (job, part, v) in [
            ("dev_mode", "", "on"),
            ("fixes", "", "2"),
            ("fixes", "", ""),
            ("rename", "", "my-pc2"),
            ("dns", id, "1.1.1.1, 1.0.0.1"),
            ("dns", id, ""),
            ("install", id, ""),
            ("feature", "TelnetClient", "on"),
            ("active_hours", "", "12-6"),
            ("pause_updates", "", &soon),
            ("pause_updates", "", ""),
            ("sync_time", "", ""),
            ("ip", id, ""),
            ("ip", id, "192.168.1.50/24"),
            ("ip", id, "192.168.1.50/24, 192.168.1.1"),
            ("set_clock", "", "2026-12-23 09:05"),
        ] {
            assert!(allowed(job, part, v), "{job} {part} {v}");
        }
        let far = day(ticks() + 60 * DAY);
        for (job, part, v) in [
            ("fixes", "", "5"),
            ("ip", id, "192.168.1.50"),
            ("ip", id, "192.168.1.0/24"),
            ("ip", id, "192.168.1.255/24"),
            ("ip", id, "192.168.1.50/24, 10.0.0.1"),
            ("ip", id, "192.168.1.50/24, "),
            ("ip", "Ethernet", ""),
            ("card", id, "off"),
            ("camera", "ROOT\\DISPLAY", "off"),
            ("format", "", "on"),
            ("dev_mode", "", "1"),
            ("dev_mode", "x", "on"),
            ("rename", "", "a b"),
            ("rename", "", "12345"),
            ("rename", "", "-a"),
            ("rename", "", ""),
            ("set_clock", "", "2026-02-30 10:00"),
            ("set_clock", "", "2026-02-03 25:00"),
            ("set_clock", "", "now"),
            ("dns", id, "1.1.1"),
            ("dns", "Ethernet", "1.1.1.1"),
            ("install", "' or 1=1", ""),
            ("feature", "/Remove", "on"),
            ("feature", "A /All", "on"),
            ("active_hours", "", "6-2"),
            ("active_hours", "", "8-8"),
            ("active_hours", "", "90-3"),
            ("pause_updates", "", &far),
            ("pause_updates", "", "2020-01-01"),
            ("startup_all", "run:Not There", "off"),
        ] {
            assert!(!allowed(job, part, v), "{job} {part} {v}");
        }
        assert_eq!(unhex(&hex("Kopfhörer \"x\"")).as_deref(), Some("Kopfhörer \"x\""));
        assert_eq!((unhex("zz"), unhex("abc"), unhex("é")), (None, None, None));
    }
}
