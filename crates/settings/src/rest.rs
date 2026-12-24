use crate::things::{Act, Thing};
use crate::win::*;
use crate::{kind, on_off_text, one, slow, switch, Control, Kind};
use std::ffi::c_void;
use windows::core::{interface, s, w, IUnknown, IUnknown_Vtbl, GUID, HRESULT, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::LPARAM;
use windows::Win32::Globalization::{EnumSystemLocalesEx, EnumUILanguagesW, GetLocaleInfoEx, MUI_LANGUAGE_NAME, LOCALE_SLOCALIZEDDISPLAYNAME, LOCALE_SPECIFICDATA, LOCALE_WINDOWS};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;

const CAPTIONS: &str = r"Software\Microsoft\Windows\CurrentVersion\ClosedCaptioning";
pub const KEYS: [&str; 1] = [CAPTIONS];

const QUIET: GUID = GUID::from_u128(0xf53321fa_34f8_4b7f_b9a3_361877cb94cf);
const ALL_ALERTS: &str = "Microsoft.QuietHoursProfile.Unrestricted";
const PRIORITY: &str = "Microsoft.QuietHoursProfile.PriorityOnly";

#[interface("6bff4732-81ec-4ffb-ae67-b6c1bc29631f")]
unsafe trait IQuietHoursSettings: IUnknown {
    fn chosen(&self, id: *mut PWSTR) -> HRESULT;
    fn choose(&self, id: PCWSTR) -> HRESULT;
}

fn quiet() -> R<IQuietHoursSettings> {
    unsafe { CoCreateInstance(&QUIET, None, CLSCTX_ALL) }.map_err(wes("do not disturb"))
}

fn quiet_read() -> R<String> {
    let mut p = PWSTR::null();
    unsafe {
        quiet()?.chosen(&mut p).ok().map_err(wes("do not disturb"))?;
        let id = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        Ok(on_off(id != ALL_ALERTS))
    }
}

fn quiet_write(v: &str) -> R<()> {
    let id = HSTRING::from(if v == "on" { PRIORITY } else { ALL_ALERTS });
    unsafe { quiet()?.choose(PCWSTR(id.as_ptr())) }.ok().map_err(wes("do not disturb"))
}

fn caption(name: &str) -> R<String> {
    Ok(reg_dword_or(CAPTIONS, name, 0)?.to_string())
}

fn named(all: &[(&str, &str)], v: &str) -> String {
    all.iter().find(|o| o.0 == v).map_or(v, |o| o.1).into()
}

fn options(all: &[(&str, &str)]) -> Control {
    Control::Pick(all.iter().map(|o| (o.0.into(), o.1.into())).collect())
}

const COLOURS: [(&str, &str); 9] =
    [("0", "Up to the video"), ("1", "White"), ("2", "Black"), ("3", "Red"), ("4", "Green"), ("5", "Blue"), ("6", "Yellow"), ("7", "Magenta"), ("8", "Cyan")];
const SIZES: [(&str, &str); 5] = [("0", "Up to the video"), ("1", "50%"), ("2", "100%"), ("3", "150%"), ("4", "200%")];
const FACES: [(&str, &str); 8] =
    [("0", "Up to the video"), ("1", "Typewriter with serifs"), ("2", "Serifs"), ("3", "Typewriter"), ("4", "Plain"), ("5", "Casual"), ("6", "Cursive"), ("7", "Small capitals")];
const EDGES: [(&str, &str); 6] = [("0", "Up to the video"), ("1", "None"), ("2", "Raised"), ("3", "Sunken"), ("4", "Outline"), ("5", "Shadow")];
const SOLID: [(&str, &str); 5] = [("0", "Up to the video"), ("1", "Solid"), ("2", "75%"), ("3", "25%"), ("4", "See-through")];

macro_rules! caption {
    ($id:literal, $name:literal, $value:literal, $all:expr) => {
        kind!(
            $id,
            $name,
            "captions subtitles video",
            "ms-settings:easeofaccess-closedcaptioning",
            || one(caption($value)?),
            |_, v| reg_set_dword(CAPTIONS, $value, num(v)?),
            |v| named(&$all, v),
            |_, _| options(&$all)
        )
    };
}

pub const KINDS: &[Kind] = &[
    slow(kind!("dnd", "Do not disturb", "quiet focus assist notifications silence", "ms-settings:quiethours", || one(quiet_read()?), |_, v| quiet_write(v), on_off_text, switch)),
    caption!("caption_color", "Text color", "CaptionColor", COLOURS),
    caption!("caption_size", "Caption size", "CaptionSize", SIZES),
    caption!("caption_font", "Caption font", "CaptionFontStyle", FACES),
    caption!("caption_edge", "Text edges", "CaptionEdgeEffect", EDGES),
    caption!("caption_back", "Behind the text", "BackgroundColor", COLOURS),
    caption!("caption_solid", "How solid that is", "BackgroundOpacity", SOLID),
    slow(kind!(
        "windows_language",
        "What Windows itself speaks",
        "display language pack interface",
        "ms-settings:regionlanguage",
        || one(speaks()?),
        |_, v| speak(v),
        language_name,
        |_, _| Control::Pick(spoken().into_iter().map(|t| (t.clone(), language_name(&t))).collect())
    )),
];

fn spoken() -> Vec<String> {
    unsafe extern "system" fn each(name: PCWSTR, out: isize) -> windows::core::BOOL {
        let name = unsafe { name.to_string() }.unwrap_or_default();
        unsafe { (*(out as *mut Vec<String>)).push(name) };
        true.into()
    }
    let mut all: Vec<String> = vec![];
    let _ = unsafe { EnumUILanguagesW(Some(each), MUI_LANGUAGE_NAME, &raw mut all as isize) };
    all
}

// The pending one is what the next sign-in will use.
fn speaks() -> R<String> {
    let first = |name| texts(&reg_bytes(HKEY_CURRENT_USER, r"Control Panel\Desktop", name)?).into_iter().next();
    first("PreferredUILanguagesPending").or_else(|| first("PreferredUILanguages")).or_else(|| spoken().into_iter().next()).ok_or_else(|| odd("display language", "none"))
}

fn speak(tag: &str) -> R<()> {
    if !spoken().iter().any(|t| t == tag) {
        return Err("That language isn't there anymore.".into());
    }
    let done = crate::gear::shell(&format!("$ErrorActionPreference = 'Stop'; Set-WinUILanguageOverride -Language '{tag}'"))?;
    if done && speaks()?.eq_ignore_ascii_case(tag) {
        Ok(())
    } else {
        Err("Windows kept its own language.".into())
    }
}

pub fn language_name(tag: &str) -> String {
    let mut b = [0u16; 256];
    unsafe { GetLocaleInfoEx(&HSTRING::from(tag), LOCALE_SLOCALIZEDDISPLAYNAME, Some(&mut b)) };
    let name = wide(&b);
    if name.is_empty() {
        tag.into()
    } else {
        name
    }
}

type SetLanguages = unsafe extern "system" fn(u16, *mut c_void) -> HRESULT;

// The same call the Windows page makes. It leaves the keyboards alone.
fn set_languages(all: &[String]) -> R<()> {
    let set: SetLanguages = unsafe {
        let m = LoadLibraryW(w!("winlangdb.dll")).map_err(wes("languages"))?;
        let f = GetProcAddress(m, s!("SetUserLanguages")).ok_or("This Windows version keeps its language list to itself.")?;
        std::mem::transmute::<unsafe extern "system" fn() -> isize, SetLanguages>(f)
    };
    let list = HSTRING::from(all.join(";"));
    unsafe { set(b';' as u16, std::mem::transmute_copy(&list)) }.ok().map_err(wes("languages"))?;
    let now = my_languages()?;
    if now.iter().map(|l| l.to_lowercase()).eq(all.iter().map(|l| l.to_lowercase())) {
        Ok(())
    } else {
        Err("Windows kept its own list.".into())
    }
}

// From the registry, because Windows gives running apps the list from when they started.
fn my_languages() -> R<Vec<String>> {
    let b = reg_bytes(HKEY_CURRENT_USER, r"Control Panel\International\User Profile", "Languages").ok_or_else(|| odd("languages", "no list"))?;
    Ok(texts(&b))
}

fn texts(b: &[u8]) -> Vec<String> {
    let all: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    all.split(|c| *c == 0).filter(|t| !t.is_empty()).map(String::from_utf16_lossy).collect()
}

pub fn move_language(tag: &str, how: Act) -> R<()> {
    let mut all = my_languages()?;
    let had = all.iter().position(|l| l == tag).map(|i| all.remove(i)).is_some();
    match how {
        Act::LanguageFirst if had => all.insert(0, tag.into()),
        Act::AddLanguage if !had && every_language().iter().any(|l| l == tag) => all.push(tag.into()),
        Act::DropLanguage if had && !all.is_empty() => {}
        _ => return Err("That language isn't there anymore.".into()),
    }
    set_languages(&all)
}

fn every_language() -> Vec<String> {
    unsafe extern "system" fn each(name: PCWSTR, _: u32, out: LPARAM) -> windows::core::BOOL {
        let name = unsafe { name.to_string() }.unwrap_or_default();
        // Only the ones with a country, and none of the odd sort orders.
        if name.contains('-') && !name.contains('_') && !name.starts_with("qps") && !name.starts_with("x-") {
            unsafe { (*(out.0 as *mut Vec<String>)).push(name) };
        }
        true.into()
    }
    let mut all: Vec<String> = vec![];
    let _ = unsafe { EnumSystemLocalesEx(Some(each), LOCALE_WINDOWS | LOCALE_SPECIFICDATA, LPARAM(&raw mut all as isize), None) };
    all
}

fn language(tag: String, note: &str, act: Act, also: Act) -> Thing {
    Thing { name: language_name(&tag), id: tag, note: note.into(), act, also, signal: None }
}

pub fn languages() -> R<Vec<Thing>> {
    let all = my_languages()?;
    let one = all.len() == 1;
    let drop = if one { Act::None } else { Act::DropLanguage };
    Ok(all
        .into_iter()
        .enumerate()
        .map(|(i, l)| if i == 0 { language(l, "First, apps try this one before the others", drop, Act::None) } else { language(l, "", Act::LanguageFirst, drop) })
        .collect())
}

pub fn more_languages() -> R<Vec<Thing>> {
    let mine = my_languages()?;
    let mut out: Vec<Thing> = every_language().into_iter().filter(|l| !mine.contains(l)).map(|l| language(l, "", Act::AddLanguage, Act::None)).collect();
    out.sort_by_key(|t| t.name.to_lowercase());
    Ok(out)
}
