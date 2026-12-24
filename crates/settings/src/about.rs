use crate::win::wide;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::GetPhysicallyInstalledSystemMemory;

const WINDOWS: PCWSTR = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
const PROCESSOR: PCWSTR = w!(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0");

pub struct About {
    pub name: String,
    pub windows: String,
    pub build: String,
    pub processor: String,
    pub memory: String,
    pub disk: String,
}

fn text(path: PCWSTR, name: &str) -> String {
    let mut out = [0u16; 256];
    let mut len = size_of_val(&out) as u32;
    let c = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, path, &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(out.as_mut_ptr().cast()), Some(&mut len)) };
    if c.is_ok() {
        wide(&out).trim().into()
    } else {
        String::new()
    }
}

fn number(path: PCWSTR, name: &str) -> u32 {
    let (mut v, mut len) = (0u32, 4u32);
    let _ = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, path, &HSTRING::from(name), RRF_RT_REG_DWORD, None, Some((&raw mut v).cast()), Some(&mut len)) };
    v
}

fn disk() -> String {
    let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let (mut free, mut all) = (0u64, 0u64);
    match unsafe { GetDiskFreeSpaceExW(&HSTRING::from(format!("{drive}\\")), Some(&mut free), Some(&mut all), None) } {
        Ok(()) => format!("{} GB free of {} GB on {drive}", free >> 30, all >> 30),
        Err(_) => String::new(),
    }
}

pub fn build() -> String {
    format!("{}.{}", text(WINDOWS, "CurrentBuild"), number(WINDOWS, "UBR"))
}

pub fn about() -> About {
    let build = text(WINDOWS, "CurrentBuild");
    let mut windows = text(WINDOWS, "ProductName");
    // Windows 11 still calls itself Windows 10 here.
    if build.parse::<u32>().is_ok_and(|b| b >= 22000) {
        windows = windows.replace("Windows 10", "Windows 11");
    }
    let mut kb = 0;
    let memory = match unsafe { GetPhysicallyInstalledSystemMemory(&mut kb) } {
        Ok(()) => format!("{} GB", kb >> 20),
        Err(_) => String::new(),
    };
    About {
        name: std::env::var("COMPUTERNAME").unwrap_or_default(),
        windows: format!("{windows} {}", text(WINDOWS, "DisplayVersion")).trim().into(),
        build: self::build(),
        processor: text(PROCESSOR, "ProcessorNameString"),
        memory,
        disk: disk(),
    }
}
