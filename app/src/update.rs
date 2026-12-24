use std::ffi::c_void;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};
use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;

use crate::win;

pub const FINISH: &str = "--finish-update";
pub const UPDATED: &str = "--updated";
pub const FAILED: &str = "--update-failed";
pub const PAGE: &str = "https://github.com/kua8/Rivoli/releases/";
const HOMES: [&str; 2] = [PAGE, "https://github.com/sonder-studio/Rivoli/releases/"];
const LATEST: &str = "https://api.github.com/repos/kua8/Rivoli/releases/latest";
const SETUP: &str = "Rivoli-Setup.exe";
const PORTABLE: &str = "Rivoli-portable.exe";
const PLAIN: &str = "Rivoli.exe";
const HELPER: &str = "Rivoli-Update.exe";
const NEWS: &str = "latest.json";
const DAY: Duration = Duration::from_secs(20 * 60 * 60);
const BIGGEST: u64 = 200 << 20;

pub struct Oops {
    pub plain: &'static str,
    pub detail: String,
}

type R<T> = Result<T, Oops>;

fn oops(plain: &'static str) -> impl Fn(&dyn std::fmt::Display) -> Oops {
    move |e| Oops { plain, detail: e.to_string() }
}

const NO_NET: &str = "GitHub didn't answer. Check your internet and try again.";
const DAMAGED: &str = "The download didn't match what GitHub has, so it wasn't used. Try again.";
const NO_DISK: &str = "Windows didn't let Rivoli save the new version. Get it from its page instead.";

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    url: String,
    size: u64,
    sha: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct New {
    pub version: String,
    setup: Option<Item>,
    plain: Option<Item>,
}

type Version = (u32, u32, u32);

fn version(s: &str) -> Option<Version> {
    let mut parts = s.strip_prefix('v').unwrap_or(s).split('.').map(|p| p.parse::<u32>().ok());
    let v = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(v)
}

fn item(all: &serde_json::Value, name: &str) -> Option<Item> {
    let one = all.as_array()?.iter().find(|a| a["name"] == name)?;
    let (url, sha) = (one["browser_download_url"].as_str()?, one["digest"].as_str()?.strip_prefix("sha256:")?);
    let good = HOMES.iter().any(|h| url.strip_prefix(h).is_some_and(|u| u.starts_with("download/"))) && sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit());
    let size = one["size"].as_u64().filter(|s| (1..=BIGGEST).contains(s))?;
    good.then(|| Item { url: url.into(), size, sha: sha.to_lowercase() })
}

fn read(news: &[u8], mine: &str) -> Option<New> {
    let v: serde_json::Value = serde_json::from_slice(news).ok()?;
    let tag = version(v["tag_name"].as_str()?)?;
    if tag <= version(mine)? || v["draft"] == true || v["prerelease"] == true {
        return None;
    }
    Some(New { version: format!("{}.{}.{}", tag.0, tag.1, tag.2), setup: item(&v["assets"], SETUP), plain: item(&v["assets"], PORTABLE).or_else(|| item(&v["assets"], PLAIN)) })
}

// Asks GitHub about once a day unless someone pressed the button.
pub fn look(dir: &Path, now: bool) -> R<Option<New>> {
    let file = dir.join(NEWS);
    let fresh = fs::metadata(&file).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e < DAY));
    let news = match fs::read(&file) {
        Ok(b) if fresh && !now => b,
        _ => {
            let b = fetch(LATEST, 1 << 20, &|_| {})?;
            if serde_json::from_slice::<serde_json::Value>(&b).ok().and_then(|v| version(v["tag_name"].as_str()?)).is_none() {
                return Err(oops(NO_NET)(&"no version in the answer"));
            }
            let _ = fs::create_dir_all(dir).and_then(|_| fs::write(&file, &b));
            b
        }
    };
    Ok(read(&news, env!("CARGO_PKG_VERSION")))
}

struct Handle(*mut c_void);

impl Handle {
    fn new(h: *mut c_void) -> R<Handle> {
        if h.is_null() { Err(net(windows::core::Error::from_thread())) } else { Ok(Handle(h)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn net(e: windows::core::Error) -> Oops {
    oops(NO_NET)(&e)
}

fn fetch(url: &str, most: u64, far: &dyn Fn(u64)) -> R<Vec<u8>> {
    let (host, path) = url.strip_prefix("https://").and_then(|u| u.split_once('/')).ok_or_else(|| oops(NO_NET)(&"not an https address"))?;
    unsafe {
        let session = Handle::new(WinHttpOpen(w!("Rivoli"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 30_000).map_err(net)?;
        let server = Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), 443, 0))?;
        let path = HSTRING::from(format!("/{path}"));
        let ask = Handle::new(WinHttpOpenRequest(server.0, w!("GET"), &path, PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        WinHttpSendRequest(ask.0, None, None, 0, 0, 0).map_err(net)?;
        WinHttpReceiveResponse(ask.0, std::ptr::null_mut()).map_err(net)?;
        let (mut code, mut len) = (0u32, 4u32);
        WinHttpQueryHeaders(ask.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some((&raw mut code).cast()), &mut len, std::ptr::null_mut()).map_err(net)?;
        if code != 200 {
            return Err(oops(NO_NET)(&format!("{host} answered {code}")));
        }
        let (mut all, mut some) = (vec![], vec![0u8; 64 << 10]);
        loop {
            let mut n = 0;
            WinHttpReadData(ask.0, some.as_mut_ptr().cast(), some.len() as u32, &mut n).map_err(net)?;
            if n == 0 {
                return Ok(all);
            }
            all.extend_from_slice(&some[..n as usize]);
            if all.len() as u64 > most {
                return Err(oops(DAMAGED)(&"longer than it should be"));
            }
            far(all.len() as u64);
        }
    }
}

fn sha(data: &[u8]) -> String {
    let mut out = [0u8; 32];
    if unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut out) }.is_err() {
        return String::new();
    }
    out.iter().map(|b| format!("{b:02x}")).collect()
}

// Nobody can change the file while this is open.
fn hold(path: &Path, want: &str) -> io::Result<File> {
    let mut f = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ.0).open(path)?;
    let mut all = vec![];
    f.read_to_end(&mut all)?;
    if sha(&all) == want { Ok(f) } else { Err(io::Error::other("the file changed")) }
}

fn again(mut f: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    for _ in 0..25 {
        if f().is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    f()
}

fn beside(exe: &Path, end: &str) -> PathBuf {
    let mut name = exe.as_os_str().to_owned();
    name.push(end);
    name.into()
}

fn swap(exe: &Path, data: &[u8]) -> io::Result<()> {
    let (new, old) = (beside(exe, ".new"), beside(exe, ".old"));
    fs::write(&new, data)?;
    let done = (|| {
        if old.exists() {
            fs::remove_file(&old)?;
        }
        fs::rename(exe, &old)?;
        fs::rename(&new, exe).inspect_err(|_| {
            let _ = fs::rename(&old, exe);
        })
    })();
    if done.is_err() {
        let _ = fs::remove_file(&new);
    }
    done
}

pub enum Ready {
    Setup { helper: PathBuf, setup: PathBuf, sha: String, exe: PathBuf },
    Plain(PathBuf),
}

static WORKING: Mutex<()> = Mutex::new(());

pub fn get(dir: &Path, new: &New, far: &dyn Fn(u32)) -> R<Ready> {
    let _one = WORKING.lock();
    let exe = std::env::current_exe().map_err(|e| oops(NO_DISK)(&e))?;
    let installed = exe.parent().is_some_and(win::is_home);
    let item = if installed { &new.setup } else { &new.plain }.as_ref().ok_or_else(|| oops("This version has no download that fits. Get it from its page instead.")(&"no matching file"))?;
    let data = fetch(&item.url, item.size, &|n| far((n * 100 / item.size) as u32))?;
    if data.len() as u64 != item.size || sha(&data) != item.sha {
        return Err(oops(DAMAGED)(&format!("{} bytes, {}", data.len(), sha(&data))));
    }
    let disk = |e: io::Error| oops(NO_DISK)(&e);
    if !installed {
        swap(&exe, &data).map_err(disk)?;
        return Ok(Ready::Plain(exe));
    }
    let dir = dir.join("update");
    fs::create_dir_all(&dir).map_err(disk)?;
    let (setup, helper) = (dir.join(SETUP), dir.join(HELPER));
    fs::write(&setup, &data).map_err(disk)?;
    fs::copy(&exe, &helper).map_err(disk)?;
    Ok(Ready::Setup { helper, setup, sha: item.sha.clone(), exe })
}

// The last thing Rivoli does before it closes.
pub fn hand_over(r: Ready) -> io::Result<()> {
    let mut next = match &r {
        Ready::Plain(exe) => {
            let mut c = Command::new(exe);
            c.arg(UPDATED);
            c
        }
        Ready::Setup { helper, setup, sha, exe } => {
            let mut c = Command::new(helper);
            c.arg(FINISH).arg(setup).arg(sha).arg(exe);
            c
        }
    };
    next.spawn().map(drop)
}

// Runs as a copy outside the installed folder, so the setup can replace Rivoli.
pub fn finish(args: &[String]) -> i32 {
    let [setup, want, exe] = args else { return 87 };
    let done = hold(Path::new(setup), want).and_then(|_held| {
        let mut c = Command::new(setup).arg("--quiet").spawn()?;
        let end = Instant::now() + Duration::from_secs(180);
        loop {
            if let Some(code) = c.try_wait()? {
                return if code.success() { Ok(()) } else { Err(io::Error::other("the setup didn't finish")) };
            }
            if Instant::now() > end {
                return Err(io::Error::other("the setup took too long"));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    });
    let _ = Command::new(exe).arg(if done.is_ok() { UPDATED } else { FAILED }).spawn();
    done.is_err() as i32
}

// What the last update left behind.
pub fn sweep(dir: &Path) {
    let _one = WORKING.lock();
    let left = dir.join("update");
    if left.is_dir() {
        let _ = again(|| fs::remove_dir_all(&left));
    }
    if let Some(old) = std::env::current_exe().ok().map(|e| beside(&e, ".old")).filter(|o| o.is_file()) {
        let _ = again(|| fs::remove_file(&old));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn news(tag: &str, url: &str, digest: &str) -> Vec<u8> {
        format!(r#"{{"tag_name":"{tag}","draft":false,"prerelease":false,"assets":[{{"name":"Rivoli.exe","size":5,"digest":"{digest}","browser_download_url":"{url}"}}]}}"#).into_bytes()
    }

    #[test]
    fn only_a_newer_version_from_the_right_place_counts() {
        let (url, digest) = (format!("{PAGE}download/v0.10.0/Rivoli.exe"), format!("sha256:{}", "a".repeat(64)));
        let new = read(&news("v0.10.0", &url, &digest), "0.9.3").unwrap();
        assert_eq!((new.version.as_str(), new.plain.is_some(), new.setup.is_some()), ("0.10.0", true, false));
        assert!(read(&news("v0.10.0", &url, &digest), "0.10.0").is_none());
        assert!(read(&news("v0.9.0", &url, &digest), "0.10.0").is_none());
        assert!(read(&news("next", &url, &digest), "0.1.0").is_none());
        assert!(read(b"nothing", "0.1.0").is_none());
        let moved = "https://github.com/sonder-studio/Rivoli/releases/download/v0.10.0/Rivoli.exe";
        assert!(read(&news("v0.10.0", moved, &digest), "0.9.3").unwrap().plain.is_some_and(|i| i.url == moved));
        let near = "https://github.com/sonder-studio/Rivoli-other/releases/download/v0.10.0/Rivoli.exe";
        for (url, digest) in [("https://example.com/Rivoli.exe", digest.as_str()), (near, &digest), (&url, "sha256:abc"), (&url, "")] {
            assert!(read(&news("v0.10.0", url, digest), "0.1.0").unwrap().plain.is_none());
        }
    }

    #[test]
    fn a_swap_keeps_the_old_one_until_the_new_one_is_there() {
        let dir = std::env::temp_dir().join(format!("rivoli-swap-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("Rivoli.exe");
        fs::write(&exe, "old").unwrap();
        swap(&exe, b"new").unwrap();
        assert_eq!((fs::read(&exe).unwrap(), fs::read(beside(&exe, ".old")).unwrap()), (b"new".to_vec(), b"old".to_vec()));
        let held = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ.0).open(&exe).unwrap();
        assert!(swap(&exe, b"newer").is_err());
        drop(held);
        assert_eq!(fs::read(&exe).unwrap(), b"new");
        assert!(!beside(&exe, ".new").exists());
        let (good, bad) = (sha(b"new"), sha(b"other"));
        assert_eq!(sha(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert!(hold(&exe, &good).is_ok() && hold(&exe, &bad).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
