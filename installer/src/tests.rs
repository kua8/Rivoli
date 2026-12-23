use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter, WindowEvent};
use slint::{LogicalPosition, PhysicalSize, Rgb8Pixel};

use crate::*;

static CLOCK: AtomicU64 = AtomicU64::new(0);

struct Offscreen(Rc<MinimalSoftwareWindow>);

impl Platform for Offscreen {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }
    fn duration_since_start(&self) -> Duration {
        Duration::from_millis(CLOCK.load(Relaxed))
    }
}

struct Room {
    at: PathBuf,
    places: Places,
}

impl Room {
    fn new(name: &str) -> Room {
        win::start_thread();
        let at = std::env::temp_dir().join(format!("rivoli-setup-test-{}-{name}", std::process::id()));
        let dir = |n: &str| {
            fs::create_dir_all(at.join(n)).unwrap();
            at.join(n)
        };
        let places = Places {
            app: at.join("Programs").join("Rivoli"),
            menu: dir("menu"),
            desktop: dir("desktop"),
            history: dir("history"),
            key: format!(r"Software\RivoliSetupTest-{}-{name}", std::process::id()),
        };
        fs::write(places.history.join("history.json"), "{}").unwrap();
        Room { at, places }
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.at);
        let _ = win::drop_key(&self.places.key);
    }
}

fn parts(version: &str, app: &[u8]) -> Parts {
    let seal = |d: &[u8]| -> &'static [u8] { packet::seal(d).unwrap().leak() };
    Parts { version: version.into(), app: seal(app), remover: seal(b"remover") }
}

fn names(dir: &std::path::Path) -> Vec<String> {
    let mut all: Vec<String> = fs::read_dir(dir).map(|d| d.flatten().map(|f| f.file_name().to_string_lossy().into()).collect()).unwrap_or_default();
    all.sort();
    all
}

#[test]
fn installs_updates_and_leaves_nothing() {
    let room = Room::new("whole");
    let p = &room.places;
    let steps = Mutex::new(vec![]);
    setup::install(p, &parts("0.1.0", b"one"), true, &|s| steps.lock().unwrap().push(s)).unwrap();
    assert_eq!(*steps.lock().unwrap(), [Step::Unpacking, Step::Closing, Step::Copying, Step::Linking, Step::Listing]);
    assert_eq!(p.installed().as_deref(), Some("0.1.0"));
    assert!(win::link_goes_to(&p.menu.join("Rivoli.lnk"), &p.exe()) && p.on_desktop());
    assert!(win::text(&p.key, "UninstallString").unwrap().ends_with("Uninstall.exe\" --uninstall"));

    setup::install(p, &parts("0.2.0", b"two"), false, &|_| {}).unwrap();
    assert_eq!((fs::read(p.exe()).unwrap(), p.installed().as_deref()), (b"two".to_vec(), Some("0.2.0")));
    assert!(!p.on_desktop());
    assert_eq!(names(&p.app), ["Rivoli.exe", "Uninstall.exe"]);

    setup::uninstall(p, false, &|_| {}).unwrap();
    assert!(!p.app.exists() && names(&p.menu).is_empty() && win::text(&p.key, "DisplayName").is_none());
    assert_eq!(names(&p.history), ["history.json"]);
}

#[test]
fn deletes_the_history_only_when_told() {
    let room = Room::new("history");
    let p = &room.places;
    setup::install(p, &parts("0.1.0", b"one"), false, &|_| {}).unwrap();
    fs::write(p.app.join("mine.txt"), "someone else's").unwrap();
    setup::uninstall(p, true, &|_| {}).unwrap();
    assert!(!p.history.exists());
    assert_eq!(names(&p.app), ["mine.txt"]);
}

#[test]
fn a_damaged_download_changes_nothing() {
    let room = Room::new("damaged");
    let p = &room.places;
    setup::install(p, &parts("0.1.0", b"one"), false, &|_| {}).unwrap();
    let mut bad = parts("0.2.0", b"two");
    let mut bytes = bad.app.to_vec();
    bytes[12] ^= 1;
    bad.app = bytes.leak();
    assert!(setup::install(p, &bad, false, &|_| {}).unwrap_err().plain.contains("damaged"));
    assert_eq!((fs::read(p.exe()).unwrap(), p.installed().as_deref()), (b"one".to_vec(), Some("0.1.0")));
}

#[test]
fn a_failed_update_puts_the_old_one_back() {
    let room = Room::new("back");
    let p = &room.places;
    setup::install(p, &parts("0.1.0", b"one"), false, &|_| {}).unwrap();
    // A folder in the way of the desktop icon makes the last part fail.
    fs::create_dir(p.desktop.join("Rivoli.lnk")).unwrap();
    assert!(setup::install(p, &parts("0.2.0", b"two"), true, &|_| {}).is_err());
    assert_eq!((fs::read(p.exe()).unwrap(), p.installed().as_deref()), (b"one".to_vec(), Some("0.1.0")));
    assert_eq!(names(&p.app), ["Rivoli.exe", "Uninstall.exe"]);
}

#[test]
fn leaves_links_to_other_copies_alone() {
    let room = Room::new("links");
    let p = &room.places;
    setup::install(p, &parts("0.1.0", b"one"), false, &|_| {}).unwrap();
    let other = room.at.join("other.exe");
    fs::write(&other, "x").unwrap();
    win::make_link(&p.desktop.join("Rivoli.lnk"), &other).unwrap();
    setup::uninstall(p, false, &|_| {}).unwrap();
    assert_eq!(names(&p.desktop), ["Rivoli.lnk"]);
}

#[test]
fn knows_which_version_is_newer() {
    assert_eq!(setup::newer("0.10.0", "0.9.9"), Ordering::Greater);
    assert_eq!(setup::newer("1.0.0", "1.0.0"), Ordering::Equal);
    assert_eq!(setup::newer("0.1.0", ""), Ordering::Greater);
}

struct Film {
    window: Rc<MinimalSoftwareWindow>,
    size: (u32, u32),
    out: PathBuf,
    n: u32,
}

impl Film {
    fn save(&self, name: &str) {
        let mut px = vec![Rgb8Pixel::default(); (self.size.0 * self.size.1) as usize];
        self.window.request_redraw();
        self.window.draw_if_needed(|r| {
            r.render(&mut px, self.size.0 as usize);
        });
        let mut e = png::Encoder::new(fs::File::create(self.out.join(name)).unwrap(), self.size.0, self.size.1);
        e.set_color(png::ColorType::Rgb);
        e.set_compression(png::Compression::Fast);
        e.write_header().unwrap().write_image_data(&px.iter().flat_map(|p| [p.r, p.g, p.b]).collect::<Vec<u8>>()).unwrap();
    }
    fn roll(&mut self, ms: u64, reel: Option<&str>) {
        for _ in 0..ms * 60 / 1000 {
            self.n += 1;
            CLOCK.store(self.n as u64 * 1000 / 60, Relaxed);
            slint::platform::update_timers_and_animations();
            match reel {
                Some(reel) => self.save(&format!("{reel}-{:04}.png", self.n)),
                None => {
                    self.window.request_redraw();
                    let mut px = vec![Rgb8Pixel::default(); (self.size.0 * self.size.1) as usize];
                    self.window.draw_if_needed(|r| {
                        r.render(&mut px, self.size.0 as usize);
                    });
                }
            }
        }
    }
    fn idle_redraws(&self) -> u32 {
        let mut px = vec![Rgb8Pixel::default(); (self.size.0 * self.size.1) as usize];
        (0..200)
            .map(|_| {
                slint::platform::update_timers_and_animations();
                self.window.draw_if_needed(|r| {
                    r.render(&mut px, self.size.0 as usize);
                }) as u32
            })
            .sum()
    }
    fn point(&self, x: f32, y: f32) {
        self.window.dispatch_event(WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
    }
}

fn scene(f: &mut Film, tag: &str, removing: bool, facts: &Facts, done: Result<(), Oops>, reel: Option<&str>, name: &str) {
    let ui = Setup::new().unwrap();
    words::speak(&ui, tag);
    prepare(&ui, removing);
    if removing {
        goodbye(&ui, facts.open);
    } else {
        welcome(&ui, facts);
    }
    ui.show().unwrap();
    f.window.set_size(PhysicalSize::new(f.size.0, f.size.1));
    f.roll(2400, reel);
    f.save(&format!("{name}-1.png"));
    assert_eq!(f.idle_redraws(), 0, "{name} keeps redrawing");
    f.point(560., 200.);
    f.roll(500, reel);
    begin(&ui, removing);
    let steps: &[Step] = if removing { &[Step::Closing, Step::Removing, Step::Listing] } else { &[Step::Unpacking, Step::Closing, Step::Copying, Step::Linking, Step::Listing] };
    for (i, s) in steps.iter().enumerate() {
        follow(&ui, removing, *s);
        f.roll(400, reel);
        if i == 2 {
            f.save(&format!("{name}-2.png"));
        }
    }
    finish(&ui, removing, done);
    f.point(1., 300.);
    f.roll(2200, reel);
    f.save(&format!("{name}-3.png"));
    ui.hide().unwrap();
}

#[test]
#[ignore = "writes pictures"]
fn draw() {
    let out = PathBuf::from(std::env::var("RIVOLI_SHOTS").expect("RIVOLI_SHOTS"));
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Offscreen(window.clone()))).unwrap();
    let scale: f32 = std::env::var("SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(1.);
    window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: scale });
    let mut f = Film { window, size: ((820. * scale) as u32, (520. * scale) as u32), out, n: 0 };
    let fresh = || Facts { version: "0.1.0".into(), had: None, open: false, size: 21 };
    let reel = std::env::var("REEL").is_ok();
    let only = std::env::var("RIVOLI_LANGUAGE").ok();
    for (tag, _) in words::LANGUAGES.iter().filter(|l| only.as_deref().map_or(l.0 == "en", |o| o == "all" || o == l.0)) {
        let name = |s: &str| if *tag == "en" { s.to_string() } else { format!("{tag}-{s}") };
        scene(&mut f, tag, false, &fresh(), Ok(()), reel.then_some("in"), &name("install"));
        scene(&mut f, tag, true, &fresh(), Ok(()), reel.then_some("out"), &name("remove"));
        scene(
            &mut f,
            tag,
            false,
            &Facts { version: "0.2.0".into(), had: Some("0.1.0".into()), open: true, size: 21 },
            Err(Oops { plain: "Another program is using Rivoli's files. Close it and try again.".into(), detail: "test".into() }),
            None,
            &name("update"),
        );
        scene(&mut f, tag, false, &Facts { version: "0.1.0".into(), had: Some("0.2.0".into()), open: true, size: 21 }, Ok(()), None, &name("back"));
    }
}

#[test]
fn every_language_says_everything() {
    let english: Vec<&str> = words::LANGUAGES[0].1.lines().collect();
    for (tag, own) in words::LANGUAGES {
        let own: Vec<&str> = own.lines().collect();
        assert_eq!(own.len(), english.len(), "{tag}");
        for (a, b) in english.iter().zip(own) {
            assert!(!b.is_empty() && a.matches("{}").count() == b.matches("{}").count(), "{tag}: {a} => {b}");
        }
    }
}
