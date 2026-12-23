use crate::simple::TOASTS;
use crate::win::*;
use crate::{audio, kind, on_off_text, one, slow, switch, Control, Kind, Spot};
use std::collections::HashMap;
use std::sync::Mutex;
use windows::core::{Interface, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Graphics::Printing::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_OK: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const FOLDER_OK: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder";
const CONSENT: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";
const GPU: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";
const EVERY_APP: &str = "DirectXUserGlobalSettings";

pub const KEYS: [&str; 5] = [RUN, RUN_OK, FOLDER_OK, GPU, crate::region::FORMATS];

const ACCESS: [(&str, &str); 24] = [
    ("location", "Location"),
    ("webcam", "Camera"),
    ("microphone", "Microphone"),
    ("userNotificationListener", "Notifications"),
    ("userAccountInformation", "Account info"),
    ("contacts", "Contacts"),
    ("appointments", "Calendar"),
    ("phoneCall", "Phone calls"),
    ("phoneCallHistory", "Call history"),
    ("email", "Email"),
    ("userDataTasks", "Tasks"),
    ("chat", "Messaging"),
    ("radios", "Radios"),
    ("bluetoothSync", "Other devices"),
    ("appDiagnostics", "App diagnostics"),
    ("documentsLibrary", "Documents"),
    ("downloadsFolder", "Downloads folder"),
    ("musicLibrary", "Music library"),
    ("picturesLibrary", "Pictures"),
    ("videosLibrary", "Videos"),
    ("broadFileSystemAccess", "File system"),
    ("graphicsCaptureWithoutBorder", "Screenshot borders"),
    ("graphicsCaptureProgrammatic", "Screenshots and recording"),
    ("systemAIModels", "Text and image generation"),
];

fn shell_name(id: &str) -> Option<String> {
    static KNOWN: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);
    let mut known = KNOWN.lock().ok()?;
    let known = known.get_or_insert_default();
    if let Some(n) = known.get(id) {
        return n.clone();
    }
    let name = reg_text(HKEY_CURRENT_USER, &format!(r"Software\Classes\AppUserModelId\{id}"), "DisplayName").filter(|n| !n.is_empty() && !n.starts_with('@')).or_else(|| unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(format!(r"shell:AppsFolder\{id}")), None).ok()?;
        let p = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let s = p.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
        s
    });
    known.insert(id.into(), name.clone());
    name
}

fn sorted(mut all: Vec<Spot>) -> R<Vec<Spot>> {
    all.sort_by_key(|s| s.place.to_lowercase());
    Ok(all)
}

fn startup_folder() -> Option<std::path::PathBuf> {
    Some(std::path::PathBuf::from(std::env::var_os("APPDATA")?).join(r"Microsoft\Windows\Start Menu\Programs\Startup"))
}

fn startup_read() -> R<Vec<Spot>> {
    let state = |path: &str, name: &str| on_off(reg_bytes(HKEY_CURRENT_USER, path, name).and_then(|b| b.first().copied()).is_none_or(|b| b & 1 == 0));
    let mut out: Vec<Spot> = reg_names(HKEY_CURRENT_USER, RUN, false)
        .into_iter()
        .filter(|n| !n.is_empty())
        .map(|n| Spot { value: state(RUN_OK, &n), place: nice(&n), part: format!("run:{n}") })
        .collect();
    for f in startup_folder().and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten() {
        let n = f.file_name().to_string_lossy().into_owned();
        if !n.eq_ignore_ascii_case("desktop.ini") {
            out.push(Spot { value: state(FOLDER_OK, &n), place: nice(n.rsplit_once('.').map_or(&n, |x| x.0)), part: format!("file:{n}") });
        }
    }
    sorted(out)
}

// "com.squirrel.Discord" and "MicrosoftEdgeAutoLaunch_1787…" are what programs call themselves here.
pub fn nice(name: &str) -> String {
    let name = if name.starts_with("MicrosoftEdgeAutoLaunch") { "Microsoft Edge" } else { name };
    let dotted = name.matches('.').count() >= 2 && !name.contains(' ');
    let last = if dotted { name.rsplit('.').next().unwrap_or(name) } else { name };
    let mut c = last.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

fn startup_write(part: &str, v: &str) -> R<()> {
    let (path, name) = match part.split_once(':') {
        Some(("run", n)) => (RUN_OK, n),
        Some((_, n)) => (FOLDER_OK, n),
        None => return Err("unknown startup app".into()),
    };
    reg_set(path, name, REG_BINARY, &crate::admin::approval(v == "on"))
}

fn toast_apps() -> R<Vec<Spot>> {
    let mut out: Vec<Spot> = vec![];
    for id in reg_names(HKEY_CURRENT_USER, TOASTS, true) {
        if id.contains("!YourPhone") {
            continue;
        }
        let Some(place) = shell_name(&id) else { continue };
        let value = on_off(reg_dword_or(&format!(r"{TOASTS}\{id}"), "Enabled", 1)? != 0);
        out.push(Spot { part: id, place, value });
    }
    sorted(out)
}

fn allowed(path: &str) -> Option<String> {
    reg_text(HKEY_CURRENT_USER, path, "Value").map(|v| on_off(v != "Deny"))
}

fn allow(path: &str, v: &str) -> R<()> {
    reg_set_text(path, "Value", if v == "on" { "Allow" } else { "Deny" })
}

fn access_read() -> R<Vec<Spot>> {
    Ok(ACCESS.iter().filter_map(|(id, name)| Some(Spot { part: id.to_string(), place: name.to_string(), value: allowed(&format!(r"{CONSENT}\{id}"))? })).collect())
}

fn access_apps(what: &str) -> R<Vec<Spot>> {
    let mut out = vec![];
    for id in reg_names(HKEY_CURRENT_USER, &format!(r"{CONSENT}\{what}"), true) {
        let Some(value) = allowed(&format!(r"{CONSENT}\{what}\{id}")) else { continue };
        let place = if id == "NonPackaged" {
            "Desktop apps".into()
        } else if id.starts_with("windows.") {
            continue;
        } else {
            match shell_name(&format!("{id}!App")) {
                Some(n) => n,
                None => nice(id.split('_').next().unwrap_or(&id).rsplit('.').next().unwrap_or(&id)),
            }
        };
        out.push(Spot { part: id, place, value });
    }
    sorted(out)
}

fn exe_of(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let got = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        got.ok()?;
        Some(String::from_utf16_lossy(&b[..n as usize]))
    }
}

fn sessions() -> R<Vec<(String, ISimpleAudioVolume)>> {
    let mut out = vec![];
    let Some(id) = audio::default_id(eRender, eConsole)? else { return Ok(out) };
    unsafe {
        let d = audio::enumerator()?.GetDevice(&HSTRING::from(id)).map_err(wes("GetDevice"))?;
        let m: IAudioSessionManager2 = d.Activate(windows::Win32::System::Com::CLSCTX_ALL, None).map_err(wes("sessions"))?;
        let all = m.GetSessionEnumerator().map_err(wes("sessions"))?;
        for i in 0..all.GetCount().map_err(wes("sessions"))? {
            let Ok(s) = all.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            let Ok(volume) = s.cast::<ISimpleAudioVolume>() else { continue };
            let who = if s.IsSystemSoundsSession().0 == 0 { Some("System sounds".into()) } else { s.GetProcessId().ok().and_then(exe_of) };
            if let Some(who) = who {
                out.push((who, volume));
            }
        }
    }
    Ok(out)
}

fn volumes() -> R<Vec<Spot>> {
    let mut out: Vec<Spot> = vec![];
    for (part, v) in sessions()? {
        if !out.iter().any(|s| s.part == part) {
            let place = nice(part.rsplit('\\').next().unwrap_or(&part).trim_end_matches(".exe"));
            let value = format!("{:.0}", unsafe { v.GetMasterVolume() }.map_err(wes("volume"))? * 100.);
            out.push(Spot { part, place, value });
        }
    }
    sorted(out)
}

pub fn printers() -> Vec<String> {
    let (mut size, mut n) = (0, 0);
    let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
    unsafe {
        let _ = EnumPrintersW(flags, PCWSTR::null(), 4, None, &mut size, &mut n);
        let mut b = vec![0u64; size as usize / 8 + 1];
        let bytes = std::slice::from_raw_parts_mut(b.as_mut_ptr().cast::<u8>(), size as usize);
        if EnumPrintersW(flags, PCWSTR::null(), 4, Some(bytes), &mut size, &mut n).is_err() {
            return vec![];
        }
        let all = std::slice::from_raw_parts(b.as_ptr().cast::<PRINTER_INFO_4W>(), n as usize);
        all.iter().filter_map(|p| p.pPrinterName.to_string().ok()).collect()
    }
}

fn printer() -> R<Vec<Spot>> {
    let mut b = [0u16; 512];
    let mut n = b.len() as u32;
    if !unsafe { GetDefaultPrinterW(Some(PWSTR(b.as_mut_ptr())), &mut n) }.as_bool() {
        return Ok(vec![]);
    }
    one(wide(&b))
}

fn gpu(name: &str, key: &str) -> Option<String> {
    let all = reg_text(HKEY_CURRENT_USER, GPU, name)?;
    all.split(';').find_map(|p| Some(p.split_once('=')?).filter(|x| x.0 == key).map(|x| x.1.to_string()))
}

pub fn choose_app() -> Option<String> {
    crate::region::choose("Apps", "*.exe")
}

pub fn add_app(file: &str) -> R<()> {
    if gpu(file, "GpuPreference").is_some() {
        return Err("It's already on the list.".into());
    }
    set_gpu(file, "GpuPreference", "0")
}

fn set_gpu(name: &str, key: &str, v: &str) -> R<()> {
    let all = reg_text(HKEY_CURRENT_USER, GPU, name).unwrap_or_default();
    let kept = all.split(';').filter(|p| !p.is_empty() && p.split_once('=').is_none_or(|x| x.0 != key));
    let out: String = kept.map(str::to_string).chain([format!("{key}={v}")]).map(|p| p + ";").collect();
    reg_set_text(GPU, name, &out)
}

const POWER: [(&str, &str); 3] = [("0", "Let Windows decide"), ("1", "Power saving"), ("2", "High performance")];

const fn level(k: Kind) -> Kind {
    Kind { level: true, ..k }
}

pub const KINDS: &[Kind] = &[
    slow(kind!("startup", "Startup app", "boot start login autostart", "ms-settings:startupapps", startup_read, startup_write, on_off_text, switch)),
    slow(kind!(
        "notify_app",
        "Notifications from",
        "app alerts mute silence",
        "ms-settings:notifications",
        toast_apps,
        |part, v| reg_set_dword(&format!(r"{TOASTS}\{part}"), "Enabled", (v == "on") as u32),
        on_off_text,
        switch
    )),
    slow(level(kind!(
        "app_volume",
        "App volume",
        "mixer sound loud quiet",
        "ms-settings:apps-volume",
        volumes,
        |part, v| {
            let to = num(v)?.min(100) as f32 / 100.;
            for (who, s) in sessions()? {
                if who == part {
                    unsafe { s.SetMasterVolume(to, std::ptr::null()) }.map_err(wes("volume"))?;
                }
            }
            Ok(())
        },
        crate::percent,
        crate::slide::<0, 100>
    ))),
    slow(kind!(
        "printer",
        "Default printer",
        "print scanner",
        "ms-settings:printers",
        printer,
        |_, v| {
            if unsafe { SetDefaultPrinterW(&HSTRING::from(v)) }.as_bool() {
                Ok(())
            } else {
                Err("That printer isn't there any more.".into())
            }
        },
        |v| v.into(),
        |_, _| Control::Pick(printers().into_iter().map(|p| (p.clone(), p)).collect())
    )),
    slow(kind!("access", "App access to", "privacy permission allow", "ms-settings:privacy", access_read, |part, v| allow(&format!(r"{CONSENT}\{part}"), v), on_off_text, switch)),
    slow(kind!(
        "mic_app",
        "Microphone access for",
        "privacy permission mic",
        "ms-settings:privacy-microphone",
        || access_apps("microphone"),
        |part, v| allow(&format!(r"{CONSENT}\microphone\{part}"), v),
        on_off_text,
        switch
    )),
    slow(kind!(
        "camera_app",
        "Camera access for",
        "privacy permission webcam",
        "ms-settings:privacy-webcam",
        || access_apps("webcam"),
        |part, v| allow(&format!(r"{CONSENT}\webcam\{part}"), v),
        on_off_text,
        switch
    )),
    slow(kind!(
        "location_app",
        "Location access for",
        "privacy permission gps",
        "ms-settings:privacy-location",
        || access_apps("location"),
        |part, v| allow(&format!(r"{CONSENT}\location\{part}"), v),
        on_off_text,
        switch
    )),
    kind!(
        "windowed_games",
        "Optimizations for windowed games",
        "graphics latency borderless fps",
        "ms-settings:display-advancedgraphics-default",
        || one(on_off(gpu(EVERY_APP, "SwapEffectUpgradeEnable").as_deref() == Some("1"))),
        |_, v| set_gpu(EVERY_APP, "SwapEffectUpgradeEnable", if v == "on" { "1" } else { "0" }),
        on_off_text,
        switch
    ),
    kind!(
        "vrr",
        "Variable refresh rate",
        "vrr gsync freesync adaptive graphics games",
        "ms-settings:display-advancedgraphics-default",
        || one(on_off(gpu(EVERY_APP, "VRROptimizeEnable").as_deref() == Some("1"))),
        |_, v| set_gpu(EVERY_APP, "VRROptimizeEnable", if v == "on" { "1" } else { "0" }),
        on_off_text,
        switch
    ),
    kind!(
        "gpu_app",
        "Graphics card for",
        "gpu performance power saving game",
        "ms-settings:display-advancedgraphics",
        || sorted(
            reg_names(HKEY_CURRENT_USER, GPU, false)
                .into_iter()
                .filter(|n| n.contains('\\'))
                .map(|n| Spot { value: gpu(&n, "GpuPreference").unwrap_or("0".into()), place: nice(n.rsplit('\\').next().unwrap_or(&n).trim_end_matches(".exe")), part: n })
                .collect()
        ),
        |part, v| set_gpu(part, "GpuPreference", v),
        |v| POWER.iter().find(|p| p.0 == v).map_or(v, |p| p.1).into(),
        |_, _| Control::Pick(POWER.iter().map(|p| (p.0.into(), p.1.into())).collect())
    ),
];
