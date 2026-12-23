use crate::win::*;
use crate::{kind, one, Control, Kind};
use windows::core::w;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

pub const COLOURS: [(&str, &str); 10] = [
    ("0078d4", "Blue"),
    ("00b7c3", "Teal"),
    ("10893e", "Green"),
    ("ffb900", "Yellow"),
    ("f7630c", "Orange"),
    ("e81123", "Red"),
    ("e3008c", "Pink"),
    ("744da9", "Purple"),
    ("6b69d6", "Iris"),
    ("5d5a58", "Gray"),
];

#[repr(C)]
#[derive(Default)]
struct Preference {
    start: u32,
    accent: u32,
}

// Windows' own Settings app uses these two; they have numbers instead of names.
type Get = unsafe extern "system" fn(*mut Preference, i32) -> i32;
type Set = unsafe extern "system" fn(*const Preference, i32) -> i32;

fn library() -> R<HMODULE> {
    unsafe { LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.map_err(wes("uxtheme"))
}

fn proc(n: usize) -> R<unsafe extern "system" fn() -> isize> {
    unsafe { GetProcAddress(library()?, windows::core::PCSTR(n as *const u8)) }.ok_or_else(|| "This Windows version keeps the accent color to itself.".into())
}

fn preference() -> R<Preference> {
    let mut p = Preference::default();
    let get: Get = unsafe { std::mem::transmute(proc(120)?) };
    unsafe { get(&mut p, 0) };
    Ok(p)
}

fn read() -> R<String> {
    let [r, g, b, _] = preference()?.accent.to_le_bytes();
    Ok(format!("{r:02x}{g:02x}{b:02x}"))
}

fn write(v: &str) -> R<()> {
    let rgb = u32::from_str_radix(v, 16).map_err(|_| "bad color")?;
    let [b, g, r, _] = rgb.to_le_bytes();
    // Start wears a slightly darker shade. Windows' own blue has one picked by hand.
    let dark = |c: u8| (c as u32 * 88 / 100) as u8;
    let start = if v == "0078d4" { [0x00, 0x67, 0xc0, 255] } else { [dark(r), dark(g), dark(b), 255] };
    let p = Preference { start: u32::from_le_bytes(start), accent: u32::from_le_bytes([r, g, b, 255]) };
    let set: Set = unsafe { std::mem::transmute(proc(122)?) };
    let done = unsafe { set(&p, 1) };
    if done < 0 {
        Err("Windows didn't take that color.".into())
    } else {
        Ok(())
    }
}

pub const KINDS: &[Kind] = &[kind!(
    "accent",
    "Accent color",
    "colour theme blue highlight",
    "ms-settings:colors",
    || one(read()?),
    |_, v| write(v),
    |v| COLOURS.iter().find(|c| c.0 == v).map_or(format!("#{v}"), |c| c.1.into()),
    |_, _| Control::Tint
)];
