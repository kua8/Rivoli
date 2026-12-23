use crate::things::{Act, Thing};
use crate::win::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use windows::core::{interface, IUnknown, IUnknown_Vtbl, BSTR, GUID, HRESULT, HSTRING, PCWSTR};
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::Registry::*;
use windows::Win32::System::WindowsProgramming::GetPrivateProfileStringW;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::Shell::{SHChangeNotify, SHLoadIndirectString, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
use windows::Win32::UI::WindowsAndMessaging::*;

const MANAGER: GUID = GUID::from_u128(0xc04b329e_5823_4415_9c93_ba44688947b0);
const THEMES: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes";
const SAVED: &str = r"Software\Rivoli\Looks";
const CURSORS: &str = r"Control Panel\Cursors";
const COPIES: [(&str, &str); 3] = [("cursors", CURSORS), ("sounds", r"AppEvents\Schemes"), ("icons", r"Software\Microsoft\Windows\CurrentVersion\Explorer\CLSID")];
// In this order: Windows would pick an accent color from the picture while it still may.
const PARTS: [&str; 9] = ["accent_auto", "wallpaper_fit", "wallpaper", "app_dark", "system_dark", "transparency", "accent", "accent_start", "accent_title"];
const KEEP: usize = 5;

#[interface("0646ebbe-c1b7-4045-8fd0-ffd65d3fc792")]
unsafe trait IThemeManager: IUnknown {
    unsafe fn current(&self, theme: *mut *mut std::ffi::c_void) -> HRESULT;
    unsafe fn apply(&self, path: std::mem::ManuallyDrop<BSTR>) -> HRESULT;
}

// This part of Windows only answers on a thread of the kind that windows live on.
fn apply(path: &Path) -> R<()> {
    let path = path.to_path_buf();
    let done = std::thread::spawn(move || {
        crate::faces::start_thread();
        let done = apply_here(&path);
        unsafe { windows::Win32::System::Com::CoUninitialize() };
        done
    });
    done.join().unwrap_or_else(|_| Err(odd("theme", "it stopped")))
}

fn apply_here(path: &Path) -> R<()> {
    let m: IThemeManager = unsafe { CoCreateInstance(&MANAGER, None, CLSCTX_ALL) }.map_err(wes("theme"))?;
    let mut path = std::mem::ManuallyDrop::new(BSTR::from(path.to_string_lossy().as_ref()));
    let done = unsafe { m.apply(std::mem::transmute_copy(&path)) }.ok().map_err(wes("theme"));
    unsafe { std::mem::ManuallyDrop::drop(&mut path) };
    done
}

fn name_of(path: &Path) -> String {
    let mut b = [0u16; 512];
    let file = HSTRING::from(path.as_os_str());
    unsafe { GetPrivateProfileStringW(windows::core::w!("Theme"), windows::core::w!("DisplayName"), PCWSTR::null(), Some(&mut b), &file) };
    let raw = wide(&b);
    let name = if raw.starts_with('@') {
        let mut out = [0u16; 512];
        let found = unsafe { SHLoadIndirectString(&HSTRING::from(expand(&raw)), &mut out, None) };
        if found.is_ok() {
            wide(&out)
        } else {
            String::new()
        }
    } else {
        raw
    };
    if name.is_empty() {
        path.file_stem().unwrap_or_default().to_string_lossy().into()
    } else {
        name
    }
}

fn current() -> String {
    reg_text(HKEY_CURRENT_USER, THEMES, "CurrentTheme").map(|p| expand(&p)).unwrap_or_default()
}

fn themes_in(dir: PathBuf, deep: bool) -> Vec<PathBuf> {
    let mut out = vec![];
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() && deep {
            out.extend(themes_in(p, false));
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("theme")) && !p.ends_with("Custom.theme") {
            out.push(p);
        }
    }
    out
}

fn list(files: Vec<PathBuf>) -> Vec<Thing> {
    let now = current();
    let mut out: Vec<Thing> = files
        .iter()
        .map(|p| {
            let id = p.to_string_lossy().to_string();
            let on = id.eq_ignore_ascii_case(&now);
            Thing { name: name_of(p), id, note: if on { "In use" } else { "" }.into(), act: if on { Act::None } else { Act::UseTheme }, also: Act::None, signal: None }
        })
        .collect();
    out.sort_by_key(|t| t.name.to_lowercase());
    out
}

fn env(name: &str) -> PathBuf {
    std::env::var_os(name).map(PathBuf::from).unwrap_or_default()
}

pub fn themes() -> Vec<Thing> {
    let mut all = themes_in(env("SystemRoot").join(r"Resources\Themes"), false);
    all.extend(themes_in(env("LOCALAPPDATA").join(r"Microsoft\Windows\Themes"), true));
    list(all)
}

pub fn contrast() -> Vec<Thing> {
    list(themes_in(env("SystemRoot").join(r"Resources\Ease of Access Themes"), false))
}

pub fn contrast_on() -> bool {
    let mut h = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    let read = unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, h.cbSize, Some((&raw mut h).cast()), Default::default()) };
    read.is_ok() && h.dwFlags.contains(HCF_HIGHCONTRASTON)
}

fn folder() -> PathBuf {
    std::env::var_os("RIVOLI_HOME").map_or_else(|| env("LOCALAPPDATA").join("Rivoli"), PathBuf::from).join("looks")
}

fn good_id(id: &str) -> bool {
    id.len() > 1 && id.starts_with(['a', 'm']) && id[1..].bytes().all(|b| b.is_ascii_digit())
}

fn saved() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = fs::read_dir(folder())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let id = e.file_name().to_string_lossy().to_string();
            let name = fs::read_to_string(e.path().join("name.txt")).ok()?;
            good_id(&id).then_some((id, name))
        })
        .collect();
    out.sort_by(|a, b| b.0[1..].cmp(&a.0[1..]));
    out
}

pub fn looks() -> Vec<Thing> {
    let mut out = vec![Thing {
        id: "+".into(),
        name: "Save how it looks now".into(),
        note: "Picture, colors, pointer, sounds and icons".into(),
        act: Act::SaveLook,
        also: Act::None,
        signal: None,
    }];
    out.extend(saved().into_iter().map(|(id, name)| {
        let note = if id.starts_with('a') { "Saved by itself before a change" } else { "Saved by you" };
        Thing { id, name, note: note.into(), act: Act::UseLook, also: Act::DropLook, signal: None }
    }));
    out
}

fn copy_key(from: &str, to: &str) -> R<()> {
    let from = match open(from, KEY_READ) {
        Ok(k) => k,
        Err(_) => return Ok(()),
    };
    let mut k = HKEY::default();
    code("registry", unsafe { RegCreateKeyExW(HKEY_CURRENT_USER, &HSTRING::from(to), None, None, REG_OPTION_NON_VOLATILE, KEY_ALL_ACCESS, None, &mut k, None) })?;
    let to = Key(k);
    code("registry", unsafe { RegCopyTreeW(from.0, None, to.0) })
}

fn drop_key(path: &str) -> R<()> {
    let c = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(path)) };
    if c == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        code("registry", c)
    }
}

pub fn save(by_hand: bool) -> R<()> {
    let id = format!("{}{}", if by_hand { "m" } else { "a" }, std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis()));
    let dir = folder().join(&id);
    let io = |e: std::io::Error| odd("saving the look", e);
    fs::create_dir_all(&dir).map_err(io)?;
    let done = fill(&dir, &id);
    if done.is_err() {
        let _ = drop_look(&id);
        return done;
    }
    for old in saved().into_iter().filter(|s| s.0.starts_with('a')).skip(KEEP) {
        let _ = drop_look(&old.0);
    }
    Ok(())
}

fn fill(dir: &Path, id: &str) -> R<()> {
    let io = |e: std::io::Error| odd("saving the look", e);
    fs::copy(current(), dir.join("look.theme")).map_err(io)?;
    let moving = reg_dword_or(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Wallpapers", "BackgroundType", 0)? > 1;
    let own = env("APPDATA").join(r"Microsoft\Windows\Themes");
    let mut text = String::new();
    for part in PARTS {
        let Some(kind) = crate::kinds().find(|k| k.id == part) else { continue };
        for (i, mut v) in crate::read(kind)?.into_iter().enumerate() {
            if part == "wallpaper" {
                let file = PathBuf::from(&v.value);
                // A slideshow or spotlight picks its own, and the theme file knows about it.
                if moving || v.value.is_empty() {
                    continue;
                }
                // Windows overwrites its own copy with the next picture.
                if file.starts_with(&own) {
                    let to = dir.join(format!("picture{i}.jpg"));
                    fs::copy(&file, &to).map_err(io)?;
                    v.value = to.to_string_lossy().into();
                }
            }
            text += &format!("{}\t{}\n", v.key, v.value);
        }
    }
    fs::write(dir.join("look.txt"), text).map_err(io)?;
    for (name, path) in COPIES {
        copy_key(path, &format!(r"{SAVED}\{id}\{name}"))?;
    }
    fs::write(dir.join("name.txt"), crate::region::now_text()).map_err(io)
}

pub fn use_theme(path: &str) -> R<()> {
    let known = themes().into_iter().chain(contrast()).any(|t| t.id == path);
    if !known {
        return Err("That theme isn't there anymore.".into());
    }
    save(false)?;
    apply(Path::new(path))
}

pub fn use_look(id: &str) -> R<()> {
    let dir = folder().join(id);
    let text = fs::read_to_string(dir.join("look.txt")).map_err(|e| odd("look", e))?;
    if !good_id(id) {
        return Err("That look isn't there anymore.".into());
    }
    save(false)?;
    apply(&dir.join("look.theme"))?;
    std::thread::sleep(Duration::from_millis(1500));

    for (name, path) in COPIES {
        copy_key(&format!(r"{SAVED}\{id}\{name}"), path)?;
    }
    let had = reg_names(HKEY_CURRENT_USER, &format!(r"{SAVED}\{id}\cursors"), false);
    let extra = reg_names(HKEY_CURRENT_USER, CURSORS, false).into_iter().filter(|n| !had.contains(n));
    let k = open(CURSORS, KEY_SET_VALUE)?;
    for n in extra {
        let _ = unsafe { RegDeleteValueW(k.0, &HSTRING::from(n)) };
    }
    unsafe {
        SystemParametersInfoW(SPI_SETCURSORS, 0, None, SPIF_SENDCHANGE).map_err(wes("pointer"))?;
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }

    let lines: Vec<(&str, &str)> = text.lines().filter_map(|l| l.split_once('\t')).collect();
    let differs = |(key, v): &&(&str, &str)| crate::read_one(key).is_ok_and(|now| now != *v);
    for _ in 0..3 {
        for (key, v) in lines.iter().filter(differs) {
            crate::write(key, v)?;
        }
        std::thread::sleep(Duration::from_millis(700));
        if !lines.iter().any(|l| differs(&l)) {
            return Ok(());
        }
    }
    let left = lines.iter().filter(differs).filter_map(|l| crate::split(l.0)).map(|k| k.0.name).collect::<Vec<_>>();
    Err(format!("Most of it is back, but Windows kept its own: {}.", left.join(", ")))
}

pub fn drop_look(id: &str) -> R<()> {
    if !good_id(id) {
        return Err("That look isn't there anymore.".into());
    }
    drop_key(&format!(r"{SAVED}\{id}"))?;
    fs::remove_dir_all(folder().join(id)).map_err(|e| odd("look", e))
}
