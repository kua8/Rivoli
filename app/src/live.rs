use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use history::By;

use crate::work::{self, Ask, Picture};
use crate::*;

struct Live {
    tell: Sender<Do>,
    seen: Receiver<Picture>,
    last: Picture,
}

impl Live {
    fn open(dir: PathBuf) -> Live {
        let ((tell, inbox), (out, seen)) = (channel(), channel());
        work::start(dir, inbox, tell.clone(), move |p| drop(out.send(p)));
        let last = seen.recv_timeout(Duration::from_secs(10)).unwrap();
        let mut l = Live { tell, seen, last };
        l.rest(2000);
        l
    }
    fn rest(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while let Ok(p) = self.seen.recv_timeout(end.saturating_duration_since(Instant::now())) {
            self.last = p;
        }
    }
    fn until(&mut self, what: &str, f: impl Fn(&Picture) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !f(&self.last) {
            self.last = self.seen.recv_timeout(end.saturating_duration_since(Instant::now())).unwrap_or_else(|_| panic!("{what}"));
        }
    }
    fn value(&self, key: &str) -> String {
        self.last.values.iter().find(|v| v.key == key).unwrap().value.clone()
    }
    fn set(&self, key: &str, v: &str) {
        println!("{}  {key} -> {v}", chrono::Local::now().format("%H:%M:%S"));
        self.tell.send(Do::Set(vec![(key.into(), v.into())])).unwrap();
    }
    fn stop(self) {
        let (done, wait) = channel();
        self.tell.send(Do::Stop(done)).unwrap();
        wait.recv_timeout(Duration::from_secs(8)).unwrap();
    }
}

fn all() -> Vec<(String, String)> {
    settings::kinds().flat_map(|k| settings::read(k).unwrap()).map(|v| (v.key, v.value)).collect()
}

struct Restore(Vec<(String, String)>);
impl Drop for Restore {
    fn drop(&mut self) {
        for (key, was) in &self.0 {
            if !key.starts_with("volume|") && settings::read_one(key).is_ok_and(|v| v != *was) {
                println!("left over, putting back: {key} -> {was}: {:?}", settings::write(key, was));
            }
        }
    }
}

#[test]
#[ignore = "changes this PC's settings for a moment"]
fn real_changes_go_out_and_back() {
    settings::start_thread();
    let before = all();
    let _restore = Restore(before.clone());
    let dir = PathBuf::from(std::env::var("RIVOLI_LIVE").expect("RIVOLI_LIVE"));
    let second = settings::display::screens().unwrap().into_iter().find(|s| !s.main).expect("a second screen");
    let mut l = Live::open(dir.clone());
    assert!(l.last.entries.is_empty(), "nothing changed yet");

    let keys = "key_repeat|";
    let was = l.value(keys);
    l.set(keys, "30");
    l.until("key repeat", |p| p.entries.len() == 1);
    assert_eq!((l.last.entries[0].by, l.last.entries[0].old.clone()), (By::Rivoli, was.clone()));
    l.tell.send(Do::Undo(1)).unwrap();
    l.until("undo", |p| p.entries[0].undone);
    l.rest(1200);
    assert_eq!((l.value(keys), l.last.entries.len()), (was.clone(), 1));

    println!("{}  key repeat -> 29, by another program", chrono::Local::now().format("%H:%M:%S"));
    settings::write(keys, "29").unwrap();
    l.until("outside change", |p| p.entries.len() == 2);
    assert_eq!(l.last.entries[1].by, By::Outside);
    settings::write(keys, "28").unwrap();
    l.until("second outside change", |p| p.entries.len() == 3);
    l.tell.send(Do::Undo(2)).unwrap();
    l.until("asks first", |p| matches!(p.ask, Some(Ask::Again { .. })));
    l.tell.send(Do::Answer(true)).unwrap();
    l.until("put back", |p| p.entries[1].undone);
    assert_eq!(settings::read_one(keys).unwrap(), was);

    let volume = before.iter().find(|v| v.0.starts_with("volume|")).unwrap().clone();
    let n: i32 = volume.1.parse().unwrap();
    for step in [1, 2, 3, 2, 1] {
        l.tell.send(Do::Slide(volume.0.clone(), (n - step).to_string())).unwrap();
        std::thread::sleep(Duration::from_millis(30));
    }
    l.set(&volume.0, &volume.1);
    l.rest(1500);
    assert_eq!((settings::read_one(&volume.0).unwrap(), l.last.entries.len()), (volume.1, 3));

    let rate = format!("refresh_rate|{}", second.path);
    l.set(&rate, "59");
    l.until("asks to keep", |p| matches!(p.ask, Some(Ask::Keep { .. })));
    assert_eq!(settings::read_one(&rate).unwrap(), "59");
    let from = Instant::now();
    l.until("goes back by itself", |p| p.ask.is_none());
    println!("went back by itself after {:.1} s", from.elapsed().as_secs_f32());
    assert_eq!((settings::read_one(&rate).unwrap(), l.last.entries.len()), (second.hz.to_string(), 3));

    let size = format!("resolution|{}", second.path);
    l.set(&size, "1680x1050");
    l.until("asks to keep", |p| matches!(p.ask, Some(Ask::Keep { .. })));
    l.tell.send(Do::Answer(false)).unwrap();
    l.until("put back", |p| p.ask.is_none());

    let scale = format!("scaling|{}", second.path);
    l.set(&scale, "125");
    l.until("asks to keep", |p| matches!(p.ask, Some(Ask::Keep { .. })));
    l.tell.send(Do::Answer(true)).unwrap();
    l.until("kept", |p| p.entries.len() == 4);
    l.tell.send(Do::Undo(4)).unwrap();
    l.until("asks to keep", |p| matches!(p.ask, Some(Ask::Keep { .. })));
    l.tell.send(Do::Answer(true)).unwrap();
    l.until("undone", |p| p.entries[3].undone);
    l.rest(1200);
    l.stop();

    settings::write(keys, "30").unwrap();
    let l = Live::open(dir);
    assert_eq!(l.last.entries.last().unwrap().by, By::Away);
    l.stop();
    settings::write(keys, &was).unwrap();

    let screens = settings::display::screens().unwrap();
    assert!(screens.contains(&second), "the second screen is where it was: {screens:?}");
    assert_eq!(all(), before);
    println!("all {} values match", before.len());
}

// Left out: these cut off sound, the network or a screen, or would wipe what was copied.
const NOT_NOW: [&str; 26] = [
    "night",
    "night_warm",
    "position",
    "hand",
    "pen_show",
    "filter",
    "mono",
    "pointer_look",
    "airplane",
    "hotspot",
    "lock_picture",
    "bluetooth",
    "wifi",
    "speaker",
    "mute",
    "microphone",
    "mic_volume",
    "mic_mute",
    "volume",
    "brightness",
    "resolution",
    "refresh_rate",
    "scaling",
    "hdr",
    "main_screen",
    "clipboard",
];
const FELT: [&str; 8] = ["accent", "main_button", "filter_keys", "mouse_keys", "toggle_keys", "orientation", "app_dark", "system_dark"];

fn other(v: &work::Shown) -> Option<String> {
    Some(match (&v.control, v.id) {
        (_, "time_zone") => ["Romance Standard Time", "W. Europe Standard Time"].into_iter().find(|z| *z != v.value)?.into(),
        (Control::Switch { other, .. }, _) => other.clone(),
        (Control::Slide { at, low, .. }, _) => (if at > low { at - 1. } else { at + 1. }).to_string(),
        (Control::Pick(o), _) => o.iter().find(|o| o.0 != v.value)?.0.clone(),
        (Control::Tint, _) => "10893e".into(),
        (Control::Picture, _) => r"C:\Windows\Web\Wallpaper\Windows\img0.jpg".into(),
        (Control::Open, _) => return None,
    })
}

fn harmless(v: &work::Shown) -> bool {
    match v.id {
        "access" => v.key.ends_with("|userDataTasks"),
        "notify_app" => v.place == "Snipping Tool",
        "app_volume" => v.place == "System sounds",
        "camera_app" | "mic_app" | "location_app" => v.place == "Camera",
        "orientation" => settings::display::screens().is_ok_and(|all| all.iter().any(|x| !x.main && v.key.ends_with(&x.path))),
        _ => true,
    }
}

#[test]
#[ignore = "changes this PC's settings for a moment"]
fn quiet_settings_go_out_and_back() {
    settings::start_thread();
    assert!(std::env::var_os("RIVOLI_REAL").is_some(), "run this from a normal terminal: apps from the Store get their own copy of the registry");
    let before = all();
    let _restore = Restore(before.clone());
    let only = std::env::var("RIVOLI_ONLY").unwrap_or_default();
    let mut l = Live::open(PathBuf::from(std::env::var("RIVOLI_LIVE").expect("RIVOLI_LIVE")).join("quiet"));
    l.tell.send(Do::Prefs(Prefs { on: true, levels: true, look: 0, mode: 0, by_hand: false, language: 0 })).unwrap();
    l.rest(300);
    let mut bad = vec![];
    let mut done = std::collections::HashSet::new();
    for v in l.last.values.clone() {
        let asked = if only.is_empty() { !NOT_NOW.contains(&v.id) && !FELT.contains(&v.id) } else { only.split(',').any(|o| o == v.id) };
        // These would put a Windows prompt on the screen.
        if settings::kinds().any(|k| k.id == v.id && k.admin) {
            continue;
        }
        if !asked || !harmless(&v) || !done.insert(v.id) {
            continue;
        }
        let Some(to) = other(&v) else { continue };
        let n = l.last.entries.len();
        l.set(&v.key, &to);
        let end = Instant::now() + Duration::from_secs(4);
        l.rest(100);
        while Instant::now() < end && l.last.entries.len() == n && l.last.notice.is_none() {
            l.rest(60);
            if matches!(l.last.ask, Some(Ask::Keep { .. })) {
                l.tell.send(Do::Answer(true)).unwrap();
            }
        }
        let went = settings::read_one(&v.key).as_ref() == Ok(&to) && l.last.entries.len() > n;
        let why = l.last.notice.clone();
        if let Some(e) = l.last.entries.get(n) {
            l.tell.send(Do::Undo(e.id)).unwrap();
        }
        l.rest(400);
        let end = Instant::now() + Duration::from_secs(8);
        while Instant::now() < end && l.last.entries.get(n).is_some_and(|e| !e.undone) && l.last.notice.is_none() {
            if matches!(l.last.ask, Some(Ask::Keep { .. })) {
                l.tell.send(Do::Answer(true)).unwrap();
            }
            l.rest(200);
        }
        let back = settings::read_one(&v.key).as_ref() == Ok(&v.value);
        if !went || !back || l.last.entries.len() != n + 1 {
            println!("{}: went {went}, back {back}, {} entries, {why:?} {:?}", v.id, l.last.entries.len() - n, l.last.notice);
            if let Some(Ask::Again { now, .. }) = &l.last.ask {
                println!("   asks first, because it is {now:?} now");
            }
            for e in &l.last.entries[n..] {
                println!("   {:?} {} {} -> {} undone {}", e.by, e.key, e.old, e.new, e.undone);
            }
            bad.push(v.id);
        }
    }
    l.rest(1500);
    println!("{} settings tried", done.len());
    l.stop();
    let after = all();
    for (key, was) in &before {
        let now = after.iter().find(|a| a.0 == *key).map(|a| &a.1);
        if now != Some(was) {
            println!("different now: {key}: {was} -> {now:?}");
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}
