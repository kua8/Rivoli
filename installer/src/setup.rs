use std::fs::{self, File};
use std::io::{self, Write};
use std::os::windows::fs::MetadataExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use windows::core::w;
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_LocalAppData, FOLDERID_Programs, FOLDERID_System, FOLDERID_UserProgramFiles};

use crate::{packet, win};

const APP: &str = "Rivoli.exe";
const REMOVER: &str = "Uninstall.exe";
const LINK: &str = "Rivoli.lnk";
const COPY: &str = "Rivoli-Uninstall-";

#[derive(Debug)]
pub struct Oops {
    pub plain: String,
    pub detail: String,
}

type R<T> = Result<T, Oops>;

fn oops(plain: &str, detail: impl std::fmt::Display) -> Oops {
    Oops { plain: plain.into(), detail: detail.to_string() }
}

fn file(what: &'static str) -> impl Fn(io::Error) -> Oops {
    move |e| {
        let plain = match e.raw_os_error() {
            Some(112 | 39) => "This drive is full. Free some space and try again.",
            Some(5) => "Windows didn't allow a change to Rivoli's folder. An antivirus may be holding it.",
            Some(32 | 33) => "Another program is using Rivoli's files. Close it and try again.",
            _ => "Windows couldn't write Rivoli's files.",
        };
        oops(plain, format!("{what}: {e}"))
    }
}

fn windows(what: &'static str, plain: &'static str) -> impl Fn(windows::core::Error) -> Oops {
    move |e| oops(plain, format!("{what}: {e}"))
}

pub struct Places {
    pub app: PathBuf,
    pub menu: PathBuf,
    pub desktop: PathBuf,
    pub history: PathBuf,
    pub key: String,
}

impl Places {
    pub fn real() -> R<Places> {
        let at = |id| win::folder(id).map_err(windows("folders", "Windows couldn't say where apps go."));
        Ok(Places {
            app: at(&FOLDERID_UserProgramFiles)?.join("Rivoli"),
            menu: at(&FOLDERID_Programs)?,
            desktop: at(&FOLDERID_Desktop)?,
            history: at(&FOLDERID_LocalAppData)?.join("Rivoli"),
            key: r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Rivoli".into(),
        })
    }
    pub fn exe(&self) -> PathBuf {
        self.app.join(APP)
    }
    pub fn installed(&self) -> Option<String> {
        self.exe().is_file().then(|| win::text(&self.key, "DisplayVersion").unwrap_or_default())
    }
    pub fn on_desktop(&self) -> bool {
        win::link_goes_to(&self.desktop.join(LINK), &self.exe())
    }
}

pub struct Parts {
    pub version: String,
    pub app: &'static [u8],
    pub remover: &'static [u8],
}

impl Parts {
    pub fn inside() -> Option<Parts> {
        Some(Parts { version: String::from_utf8(win::part(w!("VERSION"))?.to_vec()).ok()?, app: win::part(w!("APP"))?, remover: win::part(w!("REMOVER"))? })
    }
}

pub fn newer(a: &str, b: &str) -> std::cmp::Ordering {
    let split = |v: &str| -> Vec<u32> { (0..3).map(|i| v.split('.').nth(i).and_then(|p| p.parse().ok()).unwrap_or(0)).collect() };
    split(a).cmp(&split(b))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Closing,
    Unpacking,
    Copying,
    Linking,
    Listing,
    Removing,
    Forgetting,
}

struct Swap {
    live: PathBuf,
    old: Option<PathBuf>,
}

impl Swap {
    fn put(dir: &Path, name: &str, data: &[u8]) -> io::Result<Swap> {
        let (live, new) = (dir.join(name), dir.join(format!("{name}.new")));
        let written = File::create(&new).and_then(|mut f| f.write_all(data).and_then(|_| f.sync_all()));
        if let Err(e) = written {
            let _ = fs::remove_file(&new);
            return Err(e);
        }
        let mut old = None;
        if live.exists() {
            let aside = (0..20).map(|i| dir.join(format!("{name}.{i}.old"))).find(|p| !p.exists() || fs::remove_file(p).is_ok());
            let aside = aside.ok_or(io::Error::from_raw_os_error(32))?;
            again(|| fs::rename(&live, &aside))?;
            old = Some(aside);
        }
        let swap = Swap { live, old };
        match again(|| fs::rename(&new, &swap.live)) {
            Ok(()) => Ok(swap),
            Err(e) => {
                let _ = fs::remove_file(&new);
                swap.back();
                Err(e)
            }
        }
    }
    fn back(self) {
        let _ = fs::remove_file(&self.live);
        if let Some(old) = self.old {
            let _ = fs::rename(old, self.live);
        }
    }
    fn keep(self) {
        if let Some(old) = self.old {
            let _ = fs::remove_file(old);
        }
    }
}

// Antivirus and closing programs can hold a file for a moment.
fn again<T>(mut f: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for _ in 0..15 {
        match f() {
            Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 33)) => std::thread::sleep(Duration::from_millis(200)),
            done => return done,
        }
    }
    f()
}

fn close(places: &Places) -> R<()> {
    if win::close(&places.exe()) {
        return Ok(());
    }
    Err(oops("Rivoli is still open. Close it and try again.", "Rivoli didn't close in time"))
}

pub fn install(places: &Places, parts: &Parts, desktop: bool, step: &dyn Fn(Step)) -> R<()> {
    let damaged = || oops("This download is damaged. Download the setup again.", "a part didn't match its checksum");
    step(Step::Unpacking);
    let app = packet::open(parts.app).ok_or_else(damaged)?;
    let remover = packet::open(parts.remover).ok_or_else(damaged)?;
    step(Step::Closing);
    close(places)?;
    step(Step::Copying);
    let fresh = places.installed().is_none();
    fs::create_dir_all(&places.app).map_err(file("making the folder"))?;
    let first = Swap::put(&places.app, APP, &app).map_err(file("Rivoli.exe"))?;
    let second = match Swap::put(&places.app, REMOVER, &remover) {
        Ok(s) => s,
        Err(e) => {
            first.back();
            let _ = fs::remove_dir(&places.app);
            return Err(file("Uninstall.exe")(e));
        }
    };
    let size = ((app.len() + remover.len()) / 1024) as u32;
    if let Err(e) = announce(places, &parts.version, size, desktop, step) {
        first.back();
        second.back();
        if fresh {
            drop_links(places);
            let _ = win::drop_key(&places.key);
            let _ = fs::remove_dir(&places.app);
        }
        return Err(e);
    }
    first.keep();
    second.keep();
    Ok(())
}

fn announce(places: &Places, version: &str, size: u32, desktop: bool, step: &dyn Fn(Step)) -> R<()> {
    step(Step::Linking);
    let exe = places.exe();
    let menu = windows("Start menu", "Windows didn't let Rivoli into the Start menu.");
    fs::create_dir_all(&places.menu).map_err(file("the Start menu folder"))?;
    win::make_link(&places.menu.join(LINK), &exe).map_err(menu)?;
    if desktop {
        win::make_link(&places.desktop.join(LINK), &exe).map_err(windows("desktop", "Windows didn't allow an icon on the desktop. Turn that switch off and try again."))?;
    } else {
        drop_link(&places.desktop, &exe);
    }
    step(Step::Listing);
    let remover = places.app.join(REMOVER);
    let (key, exe, remover) = (&places.key, exe.display(), remover.display());
    let texts = [
        ("DisplayName", "Rivoli".into()),
        ("DisplayVersion", version.into()),
        ("Publisher", "Kua".into()),
        ("DisplayIcon", format!("{exe},0")),
        ("InstallLocation", places.app.display().to_string()),
        ("InstallDate", win::today()),
        ("UninstallString", format!("\"{remover}\" --uninstall")),
        ("QuietUninstallString", format!("\"{remover}\" --uninstall --quiet")),
    ];
    let list = || {
        texts.iter().try_for_each(|(name, value): &(&str, String)| win::set_text(key, name, value))?;
        [("EstimatedSize", size), ("NoModify", 1), ("NoRepair", 1)].iter().try_for_each(|(name, value)| win::set_number(key, name, *value))
    };
    list().map_err(windows("installed apps", "Windows didn't add Rivoli to its list of apps."))
}

fn drop_link(dir: &Path, exe: &Path) {
    let link = dir.join(LINK);
    if win::link_goes_to(&link, exe) && fs::remove_file(&link).is_ok() {
        win::refresh(&link);
    }
}

fn drop_links(places: &Places) {
    drop_link(&places.menu, &places.exe());
    drop_link(&places.desktop, &places.exe());
}

fn ours(name: &str) -> bool {
    [APP, REMOVER].iter().any(|n| name.strip_prefix(n).is_some_and(|rest| rest.is_empty() || rest == ".new" || rest.ends_with(".old")))
}

pub fn uninstall(places: &Places, history: bool, step: &dyn Fn(Step)) -> R<()> {
    step(Step::Closing);
    close(places)?;
    step(Step::Removing);
    drop_menu(places);
    let files = fs::read_dir(&places.app).into_iter().flatten().flatten().filter(|f| ours(&f.file_name().to_string_lossy()));
    for f in files {
        again(|| fs::remove_file(f.path())).map_err(file("removing"))?;
    }
    drop_links(places);
    // Stays if someone else put a file in there.
    let _ = fs::remove_dir(&places.app);
    if history {
        step(Step::Forgetting);
        forget(&places.history).map_err(file("removing the history"))?;
    }
    step(Step::Listing);
    win::drop_key(&places.key).map_err(windows("installed apps", "Windows didn't take Rivoli off its list of apps."))
}

// Only Rivoli itself can take back the menu on its taskbar button.
fn drop_menu(places: &Places) {
    let Ok(mut child) = Command::new(places.exe()).arg("--no-menu").creation_flags(CREATE_NO_WINDOW.0).spawn() else { return };
    for _ in 0..100 {
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn forget(dir: &Path) -> io::Result<()> {
    match fs::symlink_metadata(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
        Ok(m) if m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 => fs::remove_dir(dir),
        Ok(_) => again(|| fs::remove_dir_all(dir)),
    }
}

// A running program can't delete itself, so a copy in the temp folder does the work.
pub fn step_outside(places: &Places, args: &[String]) -> io::Result<bool> {
    let me = std::env::current_exe()?;
    if !me.parent().is_some_and(|dir| win::same(dir, &places.app)) {
        return Ok(false);
    }
    let copy = std::env::temp_dir().join(format!("{COPY}{}.exe", std::process::id()));
    fs::copy(&me, &copy)?;
    Command::new(&copy).args(args).current_dir(std::env::temp_dir()).spawn()?;
    Ok(true)
}

// The copy goes too, a moment after it ends.
pub fn sweep() {
    let Ok(me) = std::env::current_exe() else { return };
    let copy = me.file_name().is_some_and(|n| n.to_string_lossy().starts_with(COPY));
    if !copy {
        return;
    }
    if let Ok(system) = win::folder(&FOLDERID_System) {
        let line = r#"/d /c ping -n 3 127.0.0.1 >nul & del /f /q "%RIVOLI_COPY%""#;
        let _ = Command::new(system.join("cmd.exe")).raw_arg(line).env("RIVOLI_COPY", &me).current_dir(&system).creation_flags(CREATE_NO_WINDOW.0).spawn();
    }
}

pub fn log(e: &Oops) -> bool {
    fs::write(std::env::temp_dir().join("Rivoli-Setup.log"), format!("{}\r\n{}\r\n", e.plain, e.detail)).is_ok()
}
