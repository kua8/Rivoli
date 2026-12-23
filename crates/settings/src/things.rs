use crate::admin;
use crate::extra;
use crate::gear;
use crate::last;
use crate::rest;
use crate::themes;
use crate::win::*;
use windows::core::{Interface, BSTR, GUID, HSTRING, PCWSTR};
use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice};
use windows::Devices::Enumeration::*;
use windows::Foundation::TypedEventHandler;
use windows::Management::Deployment::PackageManager;
use windows::Win32::Foundation::*;
use windows::Win32::NetworkManagement::WiFi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::UpdateAgent::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum List {
    Installed,
    Networks,
    Paired,
    Nearby,
    Drives,
    Updates,
    Past,
    Vpn,
    Proxy,
    Adapters,
    Printers,
    Fonts,
    Keyboards,
    Layouts,
    Space,
    PcName,
    Clock,
    Features,
    Languages,
    AddApp,
    Sounds,
    Cards,
    Cameras,
    Activation,
    Recovery,
    Themes,
    Contrast,
    Looks,
    People,
    Usage,
    Defaults,
    MoreLanguages,
    Repair,
}

impl List {
    pub const ALL: [List; 33] = [
        List::Installed,
        List::Networks,
        List::Paired,
        List::Nearby,
        List::Drives,
        List::Updates,
        List::Past,
        List::Vpn,
        List::Proxy,
        List::Adapters,
        List::Printers,
        List::Fonts,
        List::Keyboards,
        List::Layouts,
        List::Space,
        List::PcName,
        List::Clock,
        List::Features,
        List::Languages,
        List::AddApp,
        List::Sounds,
        List::Cards,
        List::Cameras,
        List::Activation,
        List::Recovery,
        List::Themes,
        List::Contrast,
        List::Looks,
        List::People,
        List::Usage,
        List::Defaults,
        List::MoreLanguages,
        List::Repair,
    ];
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    None,
    Uninstall,
    Join,
    JoinNew,
    Leave,
    Forget,
    Pair,
    Unpair,
    Explore,
    Dial,
    HangUp,
    Server,
    Queue,
    AddFont,
    DropFont,
    AddKeys,
    DropKeys,
    EmptyBin,
    Rename,
    SyncTime,
    Dns,
    Install,
    FeatureOn,
    FeatureOff,
    AddApp,
    SetClock,
    SoundOn,
    SoundOff,
    AddPrinter,
    DropPrinter,
    AddVpn,
    DropVpn,
    Ip,
    CardOn,
    CardOff,
    CameraOn,
    CameraOff,
    ProductKey,
    Recover,
    UseTheme,
    SaveLook,
    UseLook,
    DropLook,
    Defaults,
    LanguageFirst,
    AddLanguage,
    DropLanguage,
    ClearDns,
    FixNetwork,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    pub id: String,
    pub name: String,
    pub note: String,
    pub act: Act,
    pub also: Act,
    pub signal: Option<u32>,
}

impl Thing {
    pub(crate) fn and(self, also: Act) -> Thing {
        Thing { also, ..self }
    }
}

pub fn load(list: List) -> R<Vec<Thing>> {
    match list {
        List::Installed => installed(),
        List::Networks => networks(),
        List::Paired => devices(true),
        List::Nearby => devices(false),
        List::Drives => Ok(drives()),
        List::Updates => updates(),
        List::Past => past(),
        List::Vpn => extra::vpns(),
        List::Proxy => Ok(extra::proxy()),
        List::Adapters => extra::adapters(),
        List::Printers => Ok(extra::printers()),
        List::Fonts => Ok(extra::fonts()),
        List::Keyboards => Ok(extra::keyboards()),
        List::Layouts => Ok(extra::layouts()),
        List::Space => Ok(extra::space()),
        List::PcName => Ok(admin::pc_name()),
        List::Clock => Ok(admin::clock()),
        List::Features => admin::features(),
        List::Sounds => crate::audio::sound_devices(),
        List::Cards => gear::cards(),
        List::Cameras => gear::cameras(),
        List::Activation => Ok(gear::activation()),
        List::Recovery => Ok(gear::recovery()),
        List::Themes => Ok(themes::themes()),
        List::Contrast => Ok(themes::contrast()),
        List::Looks => Ok(themes::looks()),
        List::People => last::people(),
        List::Usage => last::usage(),
        List::MoreLanguages => rest::more_languages(),
        List::Repair => Ok(gear::repair()),
        List::Defaults => Ok(last::defaults()),
        List::Languages => rest::languages(),
        List::AddApp => Ok(vec![Thing { id: "add".into(), name: "Add an app".into(), note: String::new(), act: Act::AddApp, also: Act::None, signal: None }]),
    }
}

pub fn act(act: Act, id: &str, secret: &str) -> R<String> {
    match act {
        Act::Rename => return admin::ask("rename", "", secret.trim()),
        Act::SyncTime => return admin::ask("sync_time", "", ""),
        Act::Dns => return admin::ask("dns", id, secret.trim()),
        Act::Install => return admin::ask("install", id, ""),
        Act::FeatureOn => return admin::ask("feature", id, "on"),
        Act::FeatureOff => return admin::ask("feature", id, "off"),
        Act::SetClock => return admin::ask("set_clock", "", secret.trim()),
        Act::Ip => return admin::ask("ip", id, secret.trim()),
        Act::CardOn => return admin::ask("card", id, "on"),
        Act::CardOff => return admin::ask("card", id, "off"),
        Act::CameraOn => return admin::ask("camera", id, "on"),
        Act::CameraOff => return admin::ask("camera", id, "off"),
        Act::None => Ok(()),
        Act::Uninstall => uninstall(id),
        Act::Join => join(id),
        Act::JoinNew => join_new(id, secret),
        Act::Leave => leave(),
        Act::Forget => forget(id),
        Act::Pair => pair(id),
        Act::Unpair => unpair(id),
        Act::Explore => start(id, ""),
        Act::Dial => extra::dial(id),
        Act::HangUp => extra::hang_up(id),
        Act::Server => extra::set_server(secret),
        Act::Queue => start("rundll32.exe", &format!("printui.dll,PrintUIEntry /o /n \"{}\"", id.replace('"', ""))),
        Act::AddFont => extra::add_font(id),
        Act::DropFont => extra::drop_font(id),
        Act::AddKeys => extra::keys(id, true),
        Act::DropKeys => extra::keys(id, false),
        Act::EmptyBin => extra::empty_bin(),
        Act::SoundOn => crate::audio::set_sound_device(id, true),
        Act::SoundOff => crate::audio::set_sound_device(id, false),
        Act::AddPrinter => start("rundll32.exe", "printui.dll,PrintUIEntry /il"),
        Act::DropPrinter => gear::drop_printer(id),
        Act::AddVpn => gear::add_vpn(secret),
        Act::DropVpn => gear::drop_vpn(id),
        Act::ProductKey => gear::product_key(),
        Act::Recover => gear::recover(),
        Act::UseTheme => themes::use_theme(id),
        Act::SaveLook => themes::save(true),
        Act::UseLook => themes::use_look(id),
        Act::DropLook => themes::drop_look(id),
        Act::Defaults => last::open_defaults(),
        Act::LanguageFirst | Act::AddLanguage | Act::DropLanguage => rest::move_language(id, act),
        Act::ClearDns => return gear::clear_dns(),
        Act::FixNetwork => return admin::ask("fix_network", "", ""),
        Act::AddApp => crate::apps::add_app(id),
    }
    .map(|()| String::new())
}

pub(crate) fn start(file: &str, args: &str) -> R<()> {
    let r = unsafe { ShellExecuteW(None, windows::core::w!("open"), &HSTRING::from(file), &HSTRING::from(args), None, SW_SHOWNORMAL) };
    if r.0 as usize > 32 {
        Ok(())
    } else {
        Err("Windows couldn't start it.".into())
    }
}

pub(crate) fn size(bytes: u64) -> String {
    let gb = bytes as f64 / (1u64 << 30) as f64;
    match gb {
        g if g >= 1000. => format!("{:.1} TB", g / 1024.),
        g if g >= 10. => format!("{g:.0} GB"),
        g if g >= 1. => format!("{g:.1} GB"),
        g => format!("{:.0} MB", (g * 1024.).max(1.)),
    }
}

pub(crate) fn joined(parts: &[&str]) -> String {
    parts.iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join(" · ")
}

const UNINSTALL: [(HKEY, &str, &str); 3] = [
    (HKEY_LOCAL_MACHINE, "m", r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
    (HKEY_LOCAL_MACHINE, "w", r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
    (HKEY_CURRENT_USER, "u", r"Software\Microsoft\Windows\CurrentVersion\Uninstall"),
];

pub(crate) fn uninstall_key(tag: &str) -> Option<(HKEY, &'static str)> {
    UNINSTALL.iter().find(|u| u.1 == tag).map(|u| (u.0, u.2))
}

fn number(root: HKEY, path: &str, name: &str) -> u32 {
    reg_bytes(root, path, name).and_then(|b| b.get(..4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))).unwrap_or(0)
}

fn installed() -> R<Vec<Thing>> {
    let mut out: Vec<Thing> = vec![];
    for (root, tag, base) in UNINSTALL {
        for key in reg_names(root, base, true) {
            let path = format!(r"{base}\{key}");
            let text = |n: &str| reg_text(root, &path, n).map(|t| t.trim().to_string()).unwrap_or_default();
            let name = text("DisplayName");
            if name.is_empty() || number(root, &path, "SystemComponent") == 1 || !text("ParentKeyName").is_empty() || !text("ReleaseType").is_empty() {
                continue;
            }
            let takes = number(root, &path, "EstimatedSize") as u64 * 1024;
            let note = joined(&[&text("Publisher"), &text("DisplayVersion"), &if takes > 0 { size(takes) } else { String::new() }]);
            let can = !text("UninstallString").is_empty() && number(root, &path, "NoRemove") != 1;
            if !out.iter().any(|t| t.name == name && t.note == note) {
                out.push(Thing { id: format!("{tag}|{key}"), name, note, act: if can { Act::Uninstall } else { Act::None }, also: Act::None, signal: None });
            }
        }
    }
    let store = PackageManager::new().and_then(|m| m.FindPackagesByUserSecurityId(&HSTRING::new())).map_err(wes("packages"))?;
    for p in store {
        if p.IsFramework().unwrap_or(true) || p.IsResourcePackage().unwrap_or(true) {
            continue;
        }
        let name = p.DisplayName().map(|n| n.to_string()).unwrap_or_default();
        let entries = p.GetAppListEntries().and_then(|l| l.Size()).unwrap_or(0);
        if name.is_empty() || name.starts_with("ms-resource:") || entries == 0 {
            continue;
        }
        let Ok(id) = p.Id() else { continue };
        let version = id.Version().map(|v| format!("{}.{}.{}", v.Major, v.Minor, v.Build)).unwrap_or_default();
        let system = p.SignatureKind().is_ok_and(|k| k == windows::ApplicationModel::PackageSignatureKind::System);
        out.push(Thing {
            id: format!("p|{}", id.FullName().map_err(wes("packages"))?),
            name,
            note: joined(&[&p.PublisherDisplayName().map(|n| n.to_string()).unwrap_or_default(), &version]),
            act: if system { Act::None } else { Act::Uninstall },
            also: Act::None,
            signal: None,
        });
    }
    out.sort_by_key(|t| t.name.to_lowercase());
    Ok(out)
}

// "C:\Program Files\App\unins.exe" /x  and  C:\Program Files\App\unins.exe /x  are both common.
pub(crate) fn command(line: &str) -> (String, String) {
    let line = line.trim();
    if let Some(rest) = line.strip_prefix('"') {
        let (file, args) = rest.split_once('"').unwrap_or((rest, ""));
        return (file.into(), args.trim().into());
    }
    if let Some(end) = line.to_ascii_lowercase().find(".exe").map(|i| i + 4) {
        return (line[..end].into(), line[end..].trim().into());
    }
    let (file, args) = line.split_once(' ').unwrap_or((line, ""));
    (file.into(), args.trim().into())
}

fn uninstall(id: &str) -> R<()> {
    let (tag, key) = id.split_once('|').ok_or("unknown app")?;
    if tag == "p" {
        let done = PackageManager::new().and_then(|m| m.RemovePackageAsync(&HSTRING::from(key))).and_then(|o| o.join()).map_err(wes("uninstall"))?;
        return match done.ExtendedErrorCode() {
            Ok(e) if e.is_err() => Err(done.ErrorText().map(|t| t.to_string()).unwrap_or_else(|_| e.message())),
            _ => Ok(()),
        };
    }
    let (root, _, base) = UNINSTALL.into_iter().find(|u| u.1 == tag).ok_or("unknown app")?;
    let path = format!(r"{base}\{key}");
    let line = reg_text(root, &path, "UninstallString").ok_or("It has no uninstaller.")?;
    if number(root, &path, "WindowsInstaller") == 1 && key.starts_with('{') {
        return start("msiexec.exe", &format!("/X{key}"));
    }
    let (file, args) = command(&line);
    start(&file, &args)
}

struct Wlan(HANDLE);
impl Drop for Wlan {
    fn drop(&mut self) {
        unsafe { WlanCloseHandle(self.0, None) };
    }
}

fn wlan() -> R<(Wlan, GUID)> {
    let (mut h, mut v) = (HANDLE::default(), 0);
    unsafe {
        code("WlanOpenHandle", WIN32_ERROR(WlanOpenHandle(2, None, &mut v, &mut h)))?;
        let w = Wlan(h);
        let mut list = std::ptr::null_mut();
        code("WlanEnumInterfaces", WIN32_ERROR(WlanEnumInterfaces(w.0, None, &mut list)))?;
        let first = ((*list).dwNumberOfItems > 0).then(|| (*list).InterfaceInfo[0].InterfaceGuid);
        WlanFreeMemory(list.cast());
        Ok((w, first.ok_or("This PC has no Wi-Fi.")?))
    }
}

fn networks() -> R<Vec<Thing>> {
    let (w, card) = wlan()?;
    let mut out: Vec<(u32, Thing)> = vec![];
    unsafe {
        WlanScan(w.0, &card, None, None, None);
        std::thread::sleep(std::time::Duration::from_millis(2500));
        let mut list = std::ptr::null_mut();
        let r = WlanGetAvailableNetworkList(w.0, &card, 0, None, &mut list);
        if r == ERROR_ACCESS_DENIED.0 {
            return Err("Windows hides Wi-Fi names until desktop apps may use your location. That switch is in Privacy.".into());
        }
        code("WlanGetAvailableNetworkList", WIN32_ERROR(r))?;
        let all = std::slice::from_raw_parts((*list).Network.as_ptr(), (*list).dwNumberOfItems as usize);
        for n in all {
            let name = String::from_utf8_lossy(&n.dot11Ssid.ucSSID[..n.dot11Ssid.uSSIDLength.min(32) as usize]).into_owned();
            if name.is_empty() {
                continue;
            }
            let on = n.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0;
            let saved = n.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE != 0;
            let simple = matches!(n.dot11DefaultAuthAlgorithm, DOT11_AUTH_ALGO_RSNA_PSK | DOT11_AUTH_ALGO_WPA3_SAE);
            let state = if on {
                "Connected"
            } else if saved {
                "Saved"
            } else if !n.bSecurityEnabled.as_bool() {
                "Open, anyone can listen in"
            } else {
                ""
            };
            let act = if on {
                Act::Leave
            } else if saved {
                Act::Join
            } else if simple {
                Act::JoinNew
            } else {
                Act::None
            };
            let rank = n.wlanSignalQuality
                + if on {
                    1000
                } else if saved {
                    200
                } else {
                    0
                };
            let sae = n.dot11DefaultAuthAlgorithm == DOT11_AUTH_ALGO_WPA3_SAE;
            let id = if act == Act::JoinNew { format!("{}|{name}", if sae { "WPA3SAE" } else { "WPA2PSK" }) } else { wide(&n.strProfileName) };
            let thing = Thing {
                id,
                name,
                note: joined(&[state, &format!("{}% signal", n.wlanSignalQuality)]),
                act,
                also: if saved || on { Act::Forget } else { Act::None },
                signal: Some(n.wlanSignalQuality),
            };
            match out.iter_mut().find(|o| o.1.name == thing.name) {
                Some(o) if o.0 >= rank => {}
                Some(o) => *o = (rank, thing),
                None => out.push((rank, thing)),
            }
        }
        WlanFreeMemory(list.cast());
    }
    out.sort_by_key(|o| std::cmp::Reverse(o.0));
    Ok(out.into_iter().map(|o| o.1).collect())
}

fn join(profile: &str) -> R<()> {
    let (w, card) = wlan()?;
    let name = HSTRING::from(profile);
    let p =
        WLAN_CONNECTION_PARAMETERS { wlanConnectionMode: wlan_connection_mode_profile, strProfile: PCWSTR(name.as_ptr()), dot11BssType: dot11_BSS_type_any, ..Default::default() };
    code("WlanConnect", WIN32_ERROR(unsafe { WlanConnect(w.0, &card, &p, None) }))?;
    for _ in 0..40 {
        std::thread::sleep(std::time::Duration::from_millis(250));
        if joined_to().as_deref() == Some(profile) {
            return Ok(());
        }
    }
    Err("It didn't connect. The password may be wrong, or the network is too far away.".into())
}

fn joined_to() -> Option<String> {
    let (w, card) = wlan().ok()?;
    let (mut size, mut data) = (0, std::ptr::null_mut());
    unsafe {
        if WlanQueryInterface(w.0, &card, wlan_intf_opcode_current_connection, None, &mut size, &mut data, None) != 0 {
            return None;
        }
        let c = &*data.cast::<WLAN_CONNECTION_ATTRIBUTES>();
        let out = (c.isState == wlan_interface_state_connected).then(|| wide(&c.strProfileName));
        WlanFreeMemory(data);
        out
    }
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn join_new(id: &str, secret: &str) -> R<()> {
    let (auth, name) = id.split_once('|').ok_or("unknown network")?;
    if !(8..=63).contains(&secret.len()) {
        return Err("Wi-Fi passwords have 8 to 63 characters.".into());
    }
    let hex: String = name.bytes().map(|b| format!("{b:02X}")).collect();
    let profile = format!(
        "<?xml version=\"1.0\"?><WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\"><name>{n}</name><SSIDConfig><SSID><hex>{hex}</hex><name>{n}</name></SSID></SSIDConfig><connectionType>ESS</connectionType><connectionMode>auto</connectionMode><MSM><security><authEncryption><authentication>{auth}</authentication><encryption>AES</encryption><useOneX>false</useOneX></authEncryption><sharedKey><keyType>passPhrase</keyType><protected>false</protected><keyMaterial>{k}</keyMaterial></sharedKey></security></MSM></WLANProfile>",
        n = xml(name),
        k = xml(secret)
    );
    let (w, card) = wlan()?;
    let mut why = 0;
    let r = unsafe { WlanSetProfile(w.0, &card, 0, &HSTRING::from(profile), None, true, None, &mut why) };
    code("WlanSetProfile", WIN32_ERROR(r))?;
    drop(w);
    join(name).inspect_err(|_| {
        let _ = forget(name);
    })
}

fn leave() -> R<()> {
    let (w, card) = wlan()?;
    code("WlanDisconnect", WIN32_ERROR(unsafe { WlanDisconnect(w.0, &card, None) }))
}

fn forget(profile: &str) -> R<()> {
    let (w, card) = wlan()?;
    code("WlanDeleteProfile", WIN32_ERROR(unsafe { WlanDeleteProfile(w.0, &card, &HSTRING::from(profile), None) }))
}

fn devices(paired: bool) -> R<Vec<Thing>> {
    let ways = [BluetoothDevice::GetDeviceSelectorFromPairingState(paired), BluetoothLEDevice::GetDeviceSelectorFromPairingState(paired)];
    let mut out: Vec<Thing> = vec![];
    for (i, way) in ways.into_iter().enumerate() {
        let way = way.map_err(wes("bluetooth"))?;
        for d in DeviceInformation::FindAllAsyncAqsFilter(&way).and_then(|o| o.join()).map_err(wes("bluetooth"))? {
            let (Ok(id), Ok(name)) = (d.Id(), d.Name()) else { continue };
            let name = name.to_string();
            if name.is_empty() || out.iter().any(|t| t.name == name) {
                continue;
            }
            let on = if i == 0 {
                BluetoothDevice::FromIdAsync(&id).and_then(|o| o.join()).and_then(|b| b.ConnectionStatus())
            } else {
                BluetoothLEDevice::FromIdAsync(&id).and_then(|o| o.join()).and_then(|b| b.ConnectionStatus())
            };
            let note = if !paired {
                "Ready to pair"
            } else if on == Ok(BluetoothConnectionStatus::Connected) {
                "Connected"
            } else {
                "Not connected"
            };
            out.push(Thing { id: id.to_string(), name, note: note.into(), act: if paired { Act::Unpair } else { Act::Pair }, also: Act::None, signal: None });
        }
    }
    out.sort_by_key(|t| (t.note != "Connected", t.name.to_lowercase()));
    Ok(out)
}

fn unpair(id: &str) -> R<()> {
    let d = DeviceInformation::CreateFromIdAsync(&HSTRING::from(id)).and_then(|o| o.join()).map_err(wes("bluetooth"))?;
    let r = d.Pairing().and_then(|p| p.UnpairAsync()).and_then(|o| o.join()).and_then(|r| r.Status()).map_err(wes("bluetooth"))?;
    if matches!(r, DeviceUnpairingResultStatus::Unpaired | DeviceUnpairingResultStatus::AlreadyUnpaired) {
        Ok(())
    } else {
        Err("Windows couldn't remove it.".into())
    }
}

fn pair(id: &str) -> R<()> {
    let d = DeviceInformation::CreateFromIdAsync(&HSTRING::from(id)).and_then(|o| o.join()).map_err(wes("bluetooth"))?;
    let custom = d.Pairing().and_then(|p| p.Custom()).map_err(wes("bluetooth"))?;
    let yes = TypedEventHandler::<DeviceInformationCustomPairing, DevicePairingRequestedEventArgs>::new(|_, a| {
        if let Some(a) = a.as_ref() {
            a.Accept()?;
        }
        Ok(())
    });
    let token = custom.PairingRequested(&yes).map_err(wes("bluetooth"))?;
    let r = custom.PairAsync(DevicePairingKinds::ConfirmOnly).and_then(|o| o.join()).and_then(|r| r.Status());
    let _ = custom.RemovePairingRequested(token);
    match r.map_err(wes("bluetooth"))? {
        DevicePairingResultStatus::Paired | DevicePairingResultStatus::AlreadyPaired => Ok(()),
        DevicePairingResultStatus::RequiredHandlerNotRegistered => Err("This one needs a code. Pair it from the Windows page.".into()),
        _ => Err("It didn't pair. Put it in pairing mode and try again.".into()),
    }
}

fn drives() -> Vec<Thing> {
    let mask = unsafe { GetLogicalDrives() };
    let mut out = vec![];
    for i in 0..26u8 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let root = format!("{}:\\", (b'A' + i) as char);
        let at = HSTRING::from(&root);
        let (mut free, mut all, mut label) = (0, 0, [0u16; 64]);
        unsafe {
            if !matches!(GetDriveTypeW(&at), 2 | 3) || GetDiskFreeSpaceExW(&at, None, Some(&mut all), Some(&mut free)).is_err() || all == 0 {
                continue;
            }
            let _ = GetVolumeInformationW(&at, Some(&mut label), None, None, None, None);
        }
        let label = wide(&label);
        let name = if label.is_empty() { format!("Drive {}", &root[..2]) } else { format!("{label} ({})", &root[..2]) };
        let used = (all - free) * 100 / all;
        out.push(Thing { id: root, name, note: format!("{} free of {}, {used}% full", size(free), size(all)), act: Act::Explore, also: Act::None, signal: None });
    }
    out
}

fn searcher() -> R<IUpdateSearcher> {
    unsafe {
        let s: IUpdateSession = CoCreateInstance(&UpdateSession, None, CLSCTX_ALL).map_err(wes("updates"))?;
        s.CreateUpdateSearcher().map_err(wes("updates"))
    }
}

fn updates() -> R<Vec<Thing>> {
    let mut out = vec![];
    unsafe {
        let found = searcher()?.Search(&BSTR::from("IsInstalled=0 and IsHidden=0")).and_then(|r| r.Updates()).map_err(wes("updates"))?;
        for i in 0..found.Count().map_err(wes("updates"))? {
            let u = found.get_Item(i).map_err(wes("updates"))?;
            let optional = u.cast::<IUpdate3>().and_then(|u| u.BrowseOnly()).is_ok_and(|b| b.as_bool());
            let ready = u.IsDownloaded().is_ok_and(|b| b.as_bool());
            let note = joined(&[if optional { "Optional" } else { "" }, if ready { "Downloaded" } else { "" }]);
            let id = u.Identity().and_then(|i| i.UpdateID()).map_err(wes("updates"))?.to_string();
            out.push(Thing { id, name: u.Title().map_err(wes("updates"))?.to_string(), note, act: Act::Install, also: Act::None, signal: None });
        }
    }
    Ok(out)
}

fn past() -> R<Vec<Thing>> {
    let mut out: Vec<Thing> = vec![];
    unsafe {
        let s = searcher()?;
        let n = s.GetTotalHistoryCount().map_err(wes("updates"))?.min(60);
        if n == 0 {
            return Ok(out);
        }
        let all = s.QueryHistory(0, n).map_err(wes("updates"))?;
        for i in 0..n {
            let Ok(u) = all.get_Item(i) else { continue };
            let name = u.Title().map(|t| t.to_string()).unwrap_or_default();
            // Defender's daily definitions and Store parts would bury everything else.
            let part = name.split('-').next().is_some_and(|p| p.len() == 12 && p.starts_with('9'));
            if name.is_empty() || part || name.contains("KB2267602") {
                continue;
            }
            let ok = u.ResultCode().is_ok_and(|c| c == orcSucceeded || c == orcSucceededWithErrors);
            let day = u.Date().map(|d| (d - 25569.) * 86400.).unwrap_or(0.);
            out.push(Thing { id: format!("{day:.0}"), name, note: if ok { "Installed" } else { "Failed" }.into(), act: Act::None, also: Act::None, signal: None });
            if out.len() == 15 {
                break;
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uninstall_lines_split() {
        let s = |a: &str| command(a);
        assert_eq!(s(r#""C:\Program Files\A\u.exe" /x 1"#), (r"C:\Program Files\A\u.exe".into(), "/x 1".into()));
        assert_eq!(s(r"C:\Program Files\A\u.EXE /x"), (r"C:\Program Files\A\u.EXE".into(), "/x".into()));
        assert_eq!(s("rundll32 a,b"), ("rundll32".into(), "a,b".into()));
    }

    #[test]
    fn sizes_read_well() {
        assert_eq!([size(1), size(3 << 30), size(52 << 30), size(2 << 40)], ["1 MB", "3.0 GB", "52 GB", "2.0 TB"]);
    }
}
