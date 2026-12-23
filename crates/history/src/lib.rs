use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::{fs, io};

const FILE: &str = "history.json";
const KEEP_FOR: i64 = 90 * 24 * 60 * 60;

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
}

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    prefs: Option<Prefs>,
    last: BTreeMap<String, (String, String)>,
    entries: Vec<Entry>,
    trial: Option<Trial>,
}

pub struct Store {
    dir: PathBuf,
    saved: Saved,
}

impl Store {
    pub fn open(dir: PathBuf) -> Store {
        let path = dir.join(FILE);
        let saved = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|_| {
                let _ = fs::rename(&path, dir.join("history.damaged.json"));
                Saved::default()
            }),
            Err(_) => Saved::default(),
        };
        Store { dir, saved }
    }

    pub fn save(&self) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let new = self.dir.join("history.new");
        fs::write(&new, serde_json::to_vec(&self.saved)?)?;
        fs::rename(new, self.dir.join(FILE))
    }

    pub fn prefs(&self) -> Prefs {
        self.saved.prefs.unwrap_or(Prefs { on: true, levels: false, look: 0, mode: 0, by_hand: false })
    }

    pub fn set_prefs(&mut self, p: Prefs) {
        self.saved.prefs = Some(p);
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
            self.saved.entries.push(Entry { id, at, by, key: s.key, name: s.name, place: s.place, old, new: s.value, old_text, new_text, undone: false });
        }
        let before = self.saved.entries.len();
        self.saved.entries.retain(|e| at - e.at < KEEP_FOR);
        changed || before != self.saved.entries.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(key: &str, value: &str, level: bool) -> Vec<Seen> {
        vec![Seen { key: key.into(), name: key.into(), place: String::new(), value: value.into(), level, text: |v| format!("<{v}>") }]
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
        s.set_prefs(Prefs { on: true, levels: true, look: 0, mode: 0, by_hand: false });
        s.see(seen("v|", "3", true), By::Outside, 12);
        assert_eq!((s.entries().len(), s.entries()[0].old.as_str()), (1, "2"));
        s.set_prefs(Prefs { on: false, levels: true, look: 0, mode: 0, by_hand: false });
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
}
