use crate::things::command;
use crate::win::*;
use std::path::{Path, PathBuf};
use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Management::Deployment::PackageManager;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, PrivateExtractIconsW, HICON, ICONINFO};

const APPS: &str = r"shell:AppsFolder\";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_32: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";

// Square, four bytes a pixel, colors already multiplied by alpha.
pub struct Face {
    pub side: u32,
    pub rgba: Vec<u8>,
}

pub fn start_thread() {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
}

pub fn has(kind: &str) -> bool {
    matches!(kind, "startup" | "startup_all" | "notify_app" | "app_volume" | "mic_app" | "camera_app" | "location_app" | "gpu_app" | "Installed" | "Defaults")
}

pub fn find(key: &str, side: u32) -> Option<Face> {
    let (kind, id) = key.split_once('|')?;
    match kind {
        "startup" => startup(HKEY_CURRENT_USER, RUN, id, side),
        "startup_all" => {
            let (which, name) = id.split_once(':')?;
            let path = if which.contains("32") { RUN_32 } else { RUN };
            startup(HKEY_LOCAL_MACHINE, path, &format!("run:{name}"), side).or_else(|| startup(HKEY_LOCAL_MACHINE, RUN_32, &format!("run:{name}"), side))
        }
        "notify_app" => {
            let own = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().find_map(|r| reg_text(r, &format!(r"Software\Classes\AppUserModelId\{id}"), "IconUri"));
            own.and_then(|p| picture(&expand(&p), side)).or_else(|| shell(&format!("{APPS}{id}"), side))
        }
        "app_volume" | "gpu_app" => file(id, side),
        "mic_app" | "camera_app" | "location_app" => store(id, side),
        "Installed" => installed(id, side),
        "Defaults" => {
            let ask = |what| {
                let (mut b, mut n) = ([0u16; 1024], 1024);
                let c = unsafe { AssocQueryStringW(ASSOCF_NONE, what, &HSTRING::from(id), PCWSTR::null(), Some(PWSTR(b.as_mut_ptr())), &mut n) };
                c.is_ok().then(|| wide(&b)).filter(|s| !s.is_empty())
            };
            let exe = ask(ASSOCSTR_EXECUTABLE).filter(|p| !p.to_ascii_lowercase().ends_with("openwith.exe"));
            ask(ASSOCSTR_APPID).and_then(|a| shell(&format!("{APPS}{a}"), side)).or_else(|| file(&exe?, side))
        }
        _ => None,
    }
}

fn file(path: &str, side: u32) -> Option<Face> {
    let path = expand(path);
    if !Path::new(&path).is_file() {
        None
    } else {
        shell(&path, side)
    }
}

fn shell(what: &str, side: u32) -> Option<Face> {
    draw(what, side, SIIGBF_ICONONLY)
}

fn picture(path: &str, side: u32) -> Option<Face> {
    let image = Path::new(path).extension().is_some_and(|e| e.eq_ignore_ascii_case("png") || e.eq_ignore_ascii_case("jpg"));
    if !Path::new(path).is_file() {
        return None;
    }
    draw(path, side, if image { SIIGBF_THUMBNAILONLY } else { SIIGBF_ICONONLY })
}

fn draw(what: &str, side: u32, how: SIIGBF) -> Option<Face> {
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(what), None).ok()?;
        let bitmap = item.GetImage(SIZE { cx: side as i32, cy: side as i32 }, how).ok()?;
        let face = pixels(bitmap, false);
        let _ = DeleteObject(bitmap.into());
        square(face?)
    }
}

fn pixels(bitmap: HBITMAP, plain: bool) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        let mut b = BITMAP::default();
        if GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some((&raw mut b).cast())) == 0 {
            return None;
        }
        let (w, h) = (b.bmWidth.unsigned_abs(), b.bmHeight.unsigned_abs());
        if w == 0 || h == 0 || w > 1024 || h > 1024 {
            return None;
        }
        let mut px = vec![0u8; (w * h * 4) as usize];
        let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: -(h as i32), biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut info = BITMAPINFO { bmiHeader: head, ..Default::default() };
        let dc = GetDC(None);
        let lines = GetDIBits(dc, bitmap, 0, h, Some(px.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        if lines == 0 {
            return None;
        }
        let solid = px.as_chunks::<4>().0.iter().all(|p| p[3] == 0);
        for p in px.as_chunks_mut::<4>().0 {
            p.swap(0, 2);
            if solid {
                p[3] = 255;
            }
            let a = p[3];
            for c in &mut p[..3] {
                *c = if plain { (*c as u16 * a as u16 / 255) as u8 } else { (*c).min(a) };
            }
        }
        Some((w, h, px))
    }
}

fn square((w, h, px): (u32, u32, Vec<u8>)) -> Option<Face> {
    if px.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
        return None;
    }
    if w == h {
        return Some(Face { side: w, rgba: px });
    }
    let side = w.max(h);
    let (x, y) = ((side - w) / 2, (side - h) / 2);
    let mut rgba = vec![0u8; (side * side * 4) as usize];
    for (i, row) in px.chunks_exact(w as usize * 4).enumerate() {
        let at = (((y + i as u32) * side + x) * 4) as usize;
        rgba[at..at + row.len()].copy_from_slice(row);
    }
    Some(Face { side, rgba })
}

// "C:\App\app.exe,-101": the number says which icon in the file.
fn numbered(text: &str, side: u32) -> Option<Face> {
    let text = expand(text.trim().trim_matches('"'));
    let (path, n) = match text.rsplit_once(',') {
        Some((p, n)) if n.trim().parse::<i32>().is_ok() => (p.trim().trim_matches('"'), n.trim().parse().unwrap_or(0)),
        _ => (text.as_str(), 0),
    };
    if n == 0 {
        return file(path, side);
    }
    let mut name = [0u16; 260];
    let long: Vec<u16> = path.encode_utf16().collect();
    name.get_mut(..long.len().min(259))?.copy_from_slice(&long[..long.len().min(259)]);
    let mut icon = [HICON::default()];
    let face = unsafe {
        if PrivateExtractIconsW(&name, n, side as i32, side as i32, Some(&mut icon), None, 0) != 1 || icon[0].is_invalid() {
            return file(path, side);
        }
        let mut i = ICONINFO::default();
        let got = GetIconInfo(icon[0], &mut i).is_ok();
        let face = if got { pixels(i.hbmColor, true).and_then(square) } else { None };
        if got {
            let _ = DeleteObject(i.hbmColor.into());
            let _ = DeleteObject(i.hbmMask.into());
        }
        let _ = DestroyIcon(icon[0]);
        face
    };
    face.or_else(|| file(path, side))
}

fn startup(root: HKEY, run: &str, id: &str, side: u32) -> Option<Face> {
    let (what, name) = id.split_once(':')?;
    if what == "file" {
        let dir = PathBuf::from(std::env::var_os("APPDATA")?).join(r"Microsoft\Windows\Start Menu\Programs\Startup");
        return file(&dir.join(name).to_string_lossy(), side);
    }
    let (exe, args) = command(&expand(&reg_text(root, run, name)?));
    let exe = PathBuf::from(exe);
    // Apps with their own updater start through it, and the updater has a plain icon.
    if let Some(app) = args.split_once("--processStart").map(|a| a.1.trim_start_matches([' ', '=']).trim_matches('"')).and_then(|a| a.split(['"', ' ']).next()) {
        let newest =
            std::fs::read_dir(exe.parent()?).ok()?.flatten().map(|e| e.path().join(app)).filter(|p| p.is_file()).max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok());
        if let Some(p) = newest {
            return file(&p.to_string_lossy(), side);
        }
    }
    file(&exe.to_string_lossy(), side)
}

fn store(family: &str, side: u32) -> Option<Face> {
    if !family.contains('_') {
        return None;
    }
    let all = PackageManager::new().and_then(|m| m.FindPackagesByUserSecurityIdPackageFamilyName(&HSTRING::new(), &HSTRING::from(family))).ok()?;
    all.into_iter().find_map(|p| package(&p, side))
}

fn package(p: &windows::ApplicationModel::Package, side: u32) -> Option<Face> {
    let first = p.GetAppListEntries().ok()?.into_iter().next()?;
    shell(&format!("{APPS}{}", first.AppUserModelId().ok()?), side)
}

fn installed(id: &str, side: u32) -> Option<Face> {
    let (tag, key) = id.split_once('|')?;
    if tag == "p" {
        let p = PackageManager::new().and_then(|m| m.FindPackageByUserSecurityIdPackageFullName(&HSTRING::new(), &HSTRING::from(key))).ok()?;
        return package(&p, side);
    }
    let (root, base) = crate::things::uninstall_key(tag)?;
    let path = format!(r"{base}\{key}");
    let text = |n: &str| reg_text(root, &path, n).filter(|t| !t.trim().is_empty());
    let installer = || reg_text(HKEY_LOCAL_MACHINE, &format!(r"SOFTWARE\Classes\Installer\Products\{}", packed(key)?), "ProductIcon");
    let named = || {
        let (dir, name) = (text("InstallLocation")?, text("DisplayName")?.to_lowercase());
        let exes = std::fs::read_dir(expand(dir.trim_matches('"'))).ok()?.flatten().map(|e| e.path());
        exes.filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")))
            .find(|p| p.file_stem().is_some_and(|s| s.len() > 2 && name.replace(' ', "").contains(&s.to_string_lossy().to_lowercase().replace(' ', ""))))
            .map(|p| p.to_string_lossy().into_owned())
    };
    text("DisplayIcon").and_then(|i| numbered(&i, side)).or_else(|| numbered(&installer()?, side)).or_else(|| file(&named()?, side))
}

// Windows Installer files its products under the id with each part turned around.
fn packed(guid: &str) -> Option<String> {
    let g: Vec<char> = guid.strip_prefix('{')?.strip_suffix('}')?.chars().filter(|c| *c != '-').collect();
    let parts = [8, 4, 4, 2, 2, 2, 2, 2, 2, 2, 2];
    let mut at = 0;
    let mut out = String::new();
    for n in parts {
        out.extend(g.get(at..at + n)?.iter().rev());
        at += n;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    #[test]
    fn installer_ids_are_turned_around() {
        assert_eq!(super::packed("{12345678-ABCD-EF01-2345-6789ABCDEF01}").as_deref(), Some("87654321DCBA10FE325476 98BADCFE10".replace(' ', "").as_str()));
    }
}
