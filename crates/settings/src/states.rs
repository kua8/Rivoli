use crate::win::*;
use windows::core::{s, w, HSTRING, PWSTR};
use windows::Security::Credentials::UI::{UserConsentVerifier, UserConsentVerifierAvailability};
use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
use windows::Win32::NetworkManagement::NetManagement::{NetApiBufferFree, NetGetJoinInformation, NetSetupDomainName};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::PropertiesSystem::PSGetPropertyKeyFromName;
use windows::Win32::UI::Shell::{IShellItem2, SHCreateItemFromParsingName};

// What can be read about the things only Windows may change, by the page that changes them.
pub fn states() -> Vec<(&'static str, String)> {
    let all = [
        ("ms-settings:yourinfo", account()),
        ("ms-settings:signinoptions", hello()),
        ("ms-settings:workplace", work()),
        ("ms-settings:windowsdefender", defender()),
        ("ms-settings:findmydevice", find_me()),
        ("ms-settings:deviceencryption", encrypted()),
        ("ms-settings:regionlanguage", speaks()),
        ("ms-settings:taskbar", widgets()),
    ];
    all.into_iter().filter_map(|(link, s)| Some((link, s?))).collect()
}

fn account() -> Option<String> {
    let name = std::env::var("USERNAME").ok()?;
    let online = !reg_names(HKEY_CURRENT_USER, r"Software\Microsoft\IdentityCRL\UserExtendedProperties", true).is_empty();
    Some(format!("{name}, {}", if online { "with a Microsoft account" } else { "an account on this PC only" }))
}

fn hello() -> Option<String> {
    let is = UserConsentVerifier::CheckAvailabilityAsync().ok()?.join().ok()?;
    let text = match is {
        UserConsentVerifierAvailability::Available => "A PIN or Windows Hello is set up",
        UserConsentVerifierAvailability::DisabledByPolicy => "Windows Hello is turned off by a policy",
        _ => "No PIN or Windows Hello yet",
    };
    Some(text.into())
}

fn work() -> Option<String> {
    let (mut name, mut how) = (PWSTR::null(), Default::default());
    let domain = unsafe {
        let ok = NetGetJoinInformation(None, &mut name, &mut how) == 0;
        let text = if ok { name.to_string().unwrap_or_default() } else { String::new() };
        if ok {
            NetApiBufferFree(Some(name.0.cast()));
        }
        text
    };
    if how == NetSetupDomainName {
        return Some(format!("Connected to {domain}"));
    }
    let cloud = !reg_names(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\CloudDomainJoin\JoinInfo", true).is_empty();
    let added = !reg_names(HKEY_CURRENT_USER, r"Software\Microsoft\Windows NT\CurrentVersion\WorkplaceJoin\JoinInfo", true).is_empty();
    Some(if cloud || added { "Connected to an organization" } else { "Not connected" }.into())
}

fn defender() -> Option<String> {
    type Health = unsafe extern "system" fn(u32, *mut i32) -> i32;
    let ask: Health = unsafe {
        let m = LoadLibraryW(w!("wscapi.dll")).ok()?;
        std::mem::transmute::<unsafe extern "system" fn() -> isize, Health>(GetProcAddress(m, s!("WscGetSecurityProviderHealth"))?)
    };
    let good = |what: u32| {
        let mut v = -1;
        (unsafe { ask(what, &mut v) } == 0).then_some(v == 0)
    };
    let (fire, virus) = (good(1)?, good(4)?);
    Some(
        match (virus, fire) {
            (true, true) => "Virus protection and firewall are on",
            (true, false) => "The firewall needs a look",
            (false, true) => "Virus protection needs a look",
            _ => "Virus protection and firewall need a look",
        }
        .into(),
    )
}

fn find_me() -> Option<String> {
    let b = reg_bytes(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\MdmCommon\SettingValues", "LocationSyncEnabled")?;
    Some(if b.first() == Some(&1) { "On" } else { "Off" }.into())
}

fn encrypted() -> Option<String> {
    let drive = std::env::var("SystemDrive").ok()? + "\\";
    let v = unsafe {
        let mut key = Default::default();
        PSGetPropertyKeyFromName(w!("System.Volume.BitLockerProtection"), &mut key).ok()?;
        let item: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(&drive), None).ok()?;
        item.GetInt32(&key).ok()?
    };
    let is = match v {
        1 => "is encrypted",
        3 => "is being encrypted",
        4 => "is being decrypted",
        5 => "is encrypted, but the protection is paused",
        6 => "is locked",
        _ => "isn't encrypted",
    };
    Some(format!("{} {is}", drive.trim_end_matches('\\')))
}

fn speaks() -> Option<String> {
    let (mut n, mut b, mut len) = (0, [0u16; 256], 256);
    unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut n, Some(PWSTR(b.as_mut_ptr())), &mut len) }.ok()?;
    Some(crate::rest::language_name(&wide(&b)))
}

fn widgets() -> Option<String> {
    let banned = reg_bytes(HKEY_LOCAL_MACHINE, r"SOFTWARE\Policies\Microsoft\Dsh", "AllowNewsAndInterests").is_some_and(|b| b.first() == Some(&0));
    let hidden = reg_dword(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "TaskbarDa").ok()? == Some(0);
    Some(if banned || hidden { "Off" } else { "On. Windows only lets its own page switch these" }.into())
}
