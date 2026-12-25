use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{fs, io};

const FILE: &str = "history.json";
const KEEP_FOR: i64 = 90 * 24 * 60 * 60;
const ONE_MOVE: i64 = 60;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum By {
    Rivoli,
    Outside,
    Away,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: i32,
    pub at: i64,
    pub by: By,
    pub key: String,
    pub name: String,
    pub place: String,
    pub old: String,
    pub new: String,
    pub old_text: String,
    pub new_text: String,
    pub undone: bool,
}

pub struct Seen {
    pub key: String,
    pub name: String,
    pub place: String,
    pub value: String,
    pub level: bool,
    pub slides: bool,
    pub text: fn(&str) -> String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trial {
    pub key: String,
    pub old: String,
    pub new: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prefs {
    pub on: bool,
    pub levels: bool,
    #[serde(default)]
    pub look: u8,
    #[serde(default)]
    pub mode: u8,
    // Only look for a new Rivoli when asked.
    #[serde(default)]
    pub by_hand: bool,
    #[serde(default)]
    pub language: u8,
}

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    prefs: Option<Prefs>,
    last: BTreeMap<String, (String, String)>,
    entries: Vec<Entry>,
    trial: Option<Trial>,
    // Nothing here means the ones Rivoli starts with.
    #[serde(default)]
    pins: Option<Vec<String>>,
    #[serde(default)]
    windows: Option<String>,
}

pub struct Store {
    dir: PathBuf,
    saved: Saved,
    // There is a history here that couldn't be read, so it must not be written over.
    unread: Cell<bool>,
}

// Another program, like a virus scanner, can have the file for a moment.
fn read(path: &Path) -> io::Result<Vec<u8>> {
    for _ in 0..10 {
        match fs::read(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => std::thread::sleep(Duration::from_millis(100)),
            done => return done,
        }
    }
    fs::read(path)
}

fn set_aside(dir: &Path) -> io::Result<()> {
    let mut to = dir.join("history.damaged.json");
    for n in 2.. {
        if !to.exists() {
            break;
        }
        to = dir.join(format!("history.damaged-{n}.json"));
    }
    fs::rename(dir.join(FILE), to)
}

impl Store {
    pub fn open(dir: PathBuf) -> Store {
        let (saved, unread) = match read(&dir.join(FILE)) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_or_else(|_| (Saved::default(), set_aside(&dir).is_err()), |s| (s, false)),
            Err(e) => (Saved::default(), e.kind() != io::ErrorKind::NotFound),
        };
        Store { dir, saved, unread: Cell::new(unread) }
    }

    pub fn save(&self) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        if self.unread.get() {
            set_aside(&self.dir)?;
            self.unread.set(false);
        }
        let new = self.dir.join("history.new");
        let mut f = fs::File::create(&new)?;
        f.write_all(&serde_json::to_vec(&self.saved)?)?;
        // Otherwise a power cut right after the rename can leave an empty file.
        f.sync_all()?;
        drop(f);
        fs::rename(new, self.dir.join(FILE))
    }

    pub fn prefs(&self) -> Prefs {
        self.saved.prefs.unwrap_or(Prefs { on: true, levels: false, look: 0, mode: 0, by_hand: false, language: 0 })
    }

    pub fn set_prefs(&mut self, p: Prefs) {
        self.saved.prefs = Some(p);
    }

    pub fn pins(&self) -> Option<&Vec<String>> {
        self.saved.pins.as_ref()
    }

    pub fn set_pins(&mut self, pins: Vec<String>) {
        self.saved.pins = Some(pins);
    }

    pub fn windows(&self) -> Option<&str> {
        self.saved.windows.as_deref()
    }

    pub fn set_windows(&mut self, build: String) {
        self.saved.windows = Some(build);
    }

    pub fn entries(&self) -> &[Entry] {
        &self.saved.entries
    }

    pub fn entry(&self, id: i32) -> Option<&Entry> {
        self.saved.entries.iter().find(|e| e.id == id)
    }

    pub fn mark_undone(&mut self, id: i32) {
        if let Some(e) = self.saved.entries.iter_mut().find(|e| e.id == id) {
            e.undone = true;
        }
    }

    pub fn clear(&mut self) {
        self.saved.entries.clear();
    }

    pub fn fold(&mut self, slides: impl Fn(&str) -> bool) {
        for e in std::mem::take(&mut self.saved.entries) {
            let slides = slides(&e.key);
            add(&mut self.saved.entries, e, slides);
        }
    }

    pub fn accept(&mut self, now: Vec<Seen>) {
        for s in now {
            let text = (s.text)(&s.value);
            self.saved.last.insert(s.key, (s.value, text));
        }
    }

    pub fn trial(&self) -> Option<&Trial> {
        self.saved.trial.as_ref()
    }

    pub fn set_trial(&mut self, t: Option<Trial>) {
        self.saved.trial = t;
    }

    pub fn see(&mut self, now: Vec<Seen>, by: By, at: i64) -> bool {
        let prefs = self.prefs();
        let mut changed = false;
        for s in now {
            let before = self.saved.last.get(&s.key).cloned();
            if before.as_ref().is_some_and(|b| b.0 == s.value) {
                continue;
            }
            changed = true;
            let new_text = (s.text)(&s.value);
            self.saved.last.insert(s.key.clone(), (s.value.clone(), new_text.clone()));
            let Some((old, old_text)) = before else { continue };
            if !prefs.on || (s.level && !prefs.levels) {
                continue;
            }
            let id = self.saved.entries.iter().map(|e| e.id).max().unwrap_or(0) + 1;
            let e = Entry { id, at, by, key: s.key, name: s.name, place: s.place, old, new: s.value, old_text, new_text, undone: false };
            add(&mut self.saved.entries, e, s.slides);
        }
        let before = self.saved.entries.len();
        self.saved.entries.retain(|e| at - e.at < KEEP_FOR);
        changed || before != self.saved.entries.len()
    }
}

// A dial or a slider passes many values on its way, but that is one change.
fn add(all: &mut Vec<Entry>, e: Entry, slides: bool) {
    let last = all.iter().rposition(|x| x.key == e.key).filter(|_| slides);
    let Some(i) = last.filter(|i| !all[*i].undone && !e.undone && all[*i].by == e.by && (0..=ONE_MOVE).contains(&(e.at - all[*i].at))) else {
        all.push(e);
        return;
    };
    let first = all.remove(i);
    if first.old != e.new {
        all.push(Entry { id: first.id, old: first.old, old_text: first.old_text, ..e });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(key: &str, value: &str, level: bool) -> Vec<Seen> {
        vec![Seen { key: key.into(), name: key.into(), place: String::new(), value: value.into(), level, slides: level, text: |v| format!("<{v}>") }]
    }

    fn store(name: &str) -> Store {
        let dir = std::env::temp_dir().join(format!("rivoli-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Store::open(dir)
    }

    #[test]
    fn the_first_look_is_not_a_change() {
        let mut s = store("first");
        assert!(s.see(seen("a|", "1", false), By::Outside, 10));
        assert!(!s.see(seen("a|", "1", false), By::Outside, 11));
        assert!(s.entries().is_empty());
        assert!(s.see(seen("a|", "2", false), By::Outside, 12));
        let e = &s.entries()[0];
        assert_eq!((e.old.as_str(), e.new.as_str(), e.old_text.as_str(), e.new_text.as_str()), ("1", "2", "<1>", "<2>"));
    }

    #[test]
    fn an_unplugged_screen_is_not_a_change() {
        let mut s = store("unplugged");
        s.see(seen("a|x", "1", false), By::Outside, 10);
        s.see(vec![], By::Outside, 11);
        s.see(seen("a|x", "1", false), By::Outside, 12);
        assert!(s.entries().is_empty());
    }

    #[test]
    fn levels_and_the_off_switch_are_respected() {
        let mut s = store("levels");
        s.see(seen("v|", "1", true), By::Outside, 10);
        s.see(seen("v|", "2", true), By::Outside, 11);
        assert!(s.entries().is_empty());
        s.set_prefs(Prefs { on: true, levels: true, look: 0, mode: 0, by_hand: false, language: 0 });
        s.see(seen("v|", "3", true), By::Outside, 12);
        assert_eq!((s.entries().len(), s.entries()[0].old.as_str()), (1, "2"));
        s.set_prefs(Prefs { on: false, levels: true, look: 0, mode: 0, by_hand: false, language: 0 });
        s.see(seen("v|", "4", true), By::Outside, 13);
        assert_eq!(s.entries().len(), 1);
    }

    #[test]
    fn it_survives_a_restart_and_forgets_after_90_days() {
        let mut s = store("restart");
        s.see(seen("a|", "1", false), By::Outside, 10);
        s.see(seen("a|", "2", false), By::Rivoli, 11);
        s.save().unwrap();
        let mut s = Store::open(s.dir.clone());
        assert_eq!(s.entries().len(), 1);
        s.see(seen("a|", "3", false), By::Away, 12);
        assert_eq!((s.entries()[1].id, s.entries()[1].by), (2, By::Away));
        s.see(vec![], By::Outside, 11 + KEEP_FOR);
        assert_eq!(s.entries().len(), 1);
        let _ = fs::remove_dir_all(&s.dir);
    }

    #[test]
    fn an_undo_adds_no_entry() {
        let mut s = store("undo");
        s.see(seen("a|", "1", false), By::Outside, 10);
        s.see(seen("a|", "2", false), By::Outside, 11);
        s.mark_undone(1);
        s.accept(seen("a|", "1", false));
        assert!(!s.see(seen("a|", "1", false), By::Rivoli, 12));
        assert!(s.entries().len() == 1 && s.entries()[0].undone);
    }

    #[test]
    fn a_damaged_file_is_set_aside() {
        let s = store("damaged");
        fs::create_dir_all(&s.dir).unwrap();
        fs::write(s.dir.join(FILE), "{nope").unwrap();
        let s = Store::open(s.dir.clone());
        assert!(s.entries().is_empty() && s.dir.join("history.damaged.json").exists());
        let _ = fs::remove_dir_all(&s.dir);
    }

    #[test]
    fn one_turn_of_a_dial_is_one_change() {
        let mut s = store("dial");
        s.set_prefs(Prefs { on: true, levels: true, look: 0, mode: 0, by_hand: false, language: 0 });
        s.see(seen("v|", "32", true), By::Outside, 100);
        for (v, at) in [("30", 101), ("34", 101), ("22", 102), ("24", 130)] {
            s.see(seen("v|", v, true), By::Outside, at);
        }
        let turned = |s: &Store| s.entries().iter().map(|e| (e.old.clone(), e.new.clone(), e.at)).collect::<Vec<_>>();
        assert_eq!(turned(&s), [("32".into(), "24".into(), 130)]);
        s.see(seen("v|", "40", true), By::Outside, 300);
        assert_eq!(s.entries().len(), 2);
        s.see(seen("v|", "24", true), By::Outside, 310);
        assert_eq!(turned(&s), [("32".into(), "24".into(), 130)]);
        s.see(seen("v|", "50", true), By::Rivoli, 140);
        assert_eq!(s.entries().len(), 2);
    }

    #[test]
    fn a_switch_flipped_twice_is_two_changes() {
        let mut s = store("switch");
        s.see(seen("a|", "1", false), By::Outside, 10);
        s.see(seen("a|", "2", false), By::Outside, 11);
        s.see(seen("a|", "1", false), By::Outside, 12);
        assert_eq!(s.entries().len(), 2);
    }

    #[test]
    fn an_older_history_folds_too() {
        let mut s = store("fold");
        s.set_prefs(Prefs { on: true, levels: true, look: 0, mode: 0, by_hand: false, language: 0 });
        for (v, at) in [("1", 1), ("2", 2), ("3", 3), ("4", 200)] {
            let mut one = seen("v|", v, true);
            one[0].slides = false;
            s.see(one, By::Outside, at);
        }
        s.fold(|_| true);
        assert_eq!(s.entries().iter().map(|e| (e.old.as_str(), e.new.as_str())).collect::<Vec<_>>(), [("1", "3"), ("3", "4")]);
    }

    #[test]
    fn a_file_in_use_is_not_an_empty_history() {
        use std::os::windows::fs::OpenOptionsExt;
        let mut s = store("in-use");
        s.see(seen("a|", "1", false), By::Outside, 10);
        s.see(seen("a|", "2", false), By::Outside, 11);
        s.save().unwrap();
        let path = s.dir.join(FILE);
        let lock = || fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();

        let held = lock();
        let soon = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            drop(held);
        });
        assert_eq!(Store::open(s.dir.clone()).entries().len(), 1);
        soon.join().unwrap();

        let held = lock();
        let blind = Store::open(s.dir.clone());
        assert!(blind.save().is_err());
        drop(held);
        blind.save().unwrap();
        let aside = fs::read_to_string(s.dir.join("history.damaged.json")).unwrap();
        assert!(aside.contains("\"new\":\"2\""));
        blind.save().unwrap();
        assert!(!s.dir.join("history.damaged-2.json").exists());
        let _ = fs::remove_dir_all(&s.dir);
    }

    #[test]
    fn a_second_damaged_file_keeps_the_first() {
        let s = store("damaged-twice");
        fs::create_dir_all(&s.dir).unwrap();
        for text in ["{first", "{second"] {
            fs::write(s.dir.join(FILE), text).unwrap();
            Store::open(s.dir.clone());
        }
        let kept = |n: &str| fs::read_to_string(s.dir.join(n)).unwrap_or_default();
        assert_eq!([kept("history.damaged.json"), kept("history.damaged-2.json")], ["{first", "{second"]);
        let _ = fs::remove_dir_all(&s.dir);
    }
}
