use std::collections::{HashSet, VecDeque};
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use history::{By, Entry, Prefs, Seen, Store, Trial};
use settings::display::{self, Screen};
use settings::{Control, Value};

const TRY_FOR: Duration = Duration::from_secs(15);
const SETTLE: Duration = Duration::from_millis(700);
const LONGEST: Duration = Duration::from_secs(4);
const JUST_NOW: i64 = 3;
const GLANCE: Duration = Duration::from_millis(40);

pub enum Do {
    Changed,
    Slide(String, String),
    Set(Vec<(String, String)>),
    Undo(i32),
    UndoAll(Vec<i32>),
    UndoLast,
    Answer(bool),
    Prefs(Prefs),
    Pins(Vec<String>),
    Clear,
    Look(bool),
    Stop(Sender<()>),
}

#[derive(Clone, PartialEq)]
pub struct Shown {
    pub id: &'static str,
    pub key: String,
    pub name: &'static str,
    pub place: String,
    pub value: String,
    pub text: String,
    pub words: &'static str,
    pub link: &'static str,
    pub level: bool,
    pub control: Control,
}

#[derive(Clone, PartialEq)]
pub enum Ask {
    Keep { name: String, text: String },
    Again { name: String, now: String, old: String },
    All(Vec<i32>),
    Clear,
}

#[derive(Clone)]
pub struct Picture {
    pub values: Vec<Shown>,
    pub screens: Vec<Screen>,
    pub entries: Vec<Entry>,
    pub prefs: Prefs,
    pub pins: Option<Vec<String>>,
    pub ask: Option<Ask>,
    pub notice: Option<String>,
    pub notice_link: &'static str,
    pub beat: i32,
}

struct Trying {
    trial: Trial,
    until: Instant,
    was_saved: bool,
    undo: Option<i32>,
}

struct Worker<F> {
    dir: PathBuf,
    store: Store,
    values: Vec<Value>,
    held: HashSet<String>,
    trying: Option<Trying>,
    // The two halves of dark mode, when one press changed both.
    pairs: Vec<[i32; 2]>,
    ask: Option<Ask>,
    again: Option<i32>,
    notice: Option<String>,
    notice_link: &'static str,
    beat: i32,
    began: i64,
    show: F,
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn shown(v: &Value) -> Shown {
    let part = v.key.split_once('|').map_or("", |k| k.1);
    Shown {
        id: v.kind.id,
        key: v.key.clone(),
        name: v.kind.name,
        place: v.place.clone(),
        value: v.value.clone(),
        text: (v.kind.show)(&v.value),
        words: v.kind.words,
        link: v.kind.link,
        level: v.kind.level,
        control: (v.kind.control)(part, &v.value),
    }
}

fn seen(v: &Value) -> Seen {
    Seen { key: v.key.clone(), name: v.kind.name.into(), place: v.place.clone(), value: v.value.clone(), level: v.kind.level, slides: slides(&v.key), text: v.kind.show }
}

const SLIDES: [&str; 13] = [
    "brightness",
    "volume",
    "mic_volume",
    "app_volume",
    "pad_speed",
    "pointer_speed",
    "scroll_lines",
    "double_click",
    "key_repeat",
    "text_size",
    "pointer_size",
    "night_warm",
    "caret",
];

fn slides(key: &str) -> bool {
    SLIDES.iter().any(|id| key.split('|').next() == Some(id))
}

fn is_mode(key: &str) -> bool {
    ["resolution|", "refresh_rate|", "orientation|", "position|"].iter().any(|k| key.starts_with(k))
}

fn related(a: &str, b: &str) -> bool {
    a == b || (is_mode(a) && is_mode(b) && a.split_once('|').map(|k| k.1) == b.split_once('|').map(|k| k.1))
}

fn updated(build: &str, changed: usize) -> Option<String> {
    match changed {
        0 => None,
        1 => Some(format!("Windows updated to {build} since last time, and one setting is different now.")),
        n => Some(format!("Windows updated to {build} since last time, and {n} settings are different now.")),
    }
}

pub struct Back {
    pub key: String,
    pub want: String,
    pub ids: Vec<i32>,
}

// Volume and brightness from when they were kept stay out of sight while they aren't.
fn listed(entries: &[Entry], levels: bool) -> Vec<Entry> {
    entries.iter().filter(|e| levels || settings::split(&e.key).is_none_or(|(k, _)| !k.level)).cloned().collect()
}

// Where each setting goes when all of these changes are undone, leaving out any that moved again since.
pub fn all_back<'a>(entries: &[Entry], ids: &[i32], now: impl Fn(&str) -> Option<&'a str>) -> Vec<Back> {
    let mut out: Vec<(Back, &str)> = vec![];
    for e in entries.iter().filter(|e| ids.contains(&e.id) && !e.undone) {
        if settings::split(&e.key).is_none_or(|(k, _)| k.ask || k.admin) {
            continue;
        }
        match out.iter_mut().find(|b| b.0.key == e.key) {
            Some((b, last)) => {
                b.ids.push(e.id);
                *last = &e.new;
            }
            None => out.push((Back { key: e.key.clone(), want: e.old.clone(), ids: vec![e.id] }, &e.new)),
        }
    }
    out.into_iter().filter(|(b, last)| now(&b.key) == Some(last) && b.want != **last).map(|b| b.0).collect()
}

// The newest change made here since Rivoli opened that is still in place.
fn last_made(entries: &[Entry], began: i64, now: impl Fn(&str) -> Option<String>) -> Option<&Entry> {
    entries.iter().rev().find(|e| e.by == By::Rivoli && !e.undone && e.at >= began && now(&e.key).as_ref() == Some(&e.new))
}

fn wait_for(key: &str, want: &str) -> Result<String, String> {
    let from = Instant::now();
    loop {
        let got = settings::read_one(key);
        if got.as_deref() == Ok(want) || from.elapsed() > Duration::from_millis(1500) {
            return got;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

// Every problem once per run, in Windows' own words.
pub fn log_problem(dir: &std::path::Path, what: &str, e: &str) {
    static SEEN: std::sync::Mutex<Option<HashSet<String>>> = std::sync::Mutex::new(None);
    let line = format!("{what}: {}", e.replace('\u{1}', "").replace(['\r', '\n'], " "));
    let new = SEEN.lock().is_ok_and(|mut s| s.get_or_insert_default().insert(line.clone()));
    if new && std::fs::create_dir_all(dir).is_ok() {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("problems.log")) {
            let _ = writeln!(f, "{}\t{line}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"));
        }
    }
}

fn change(key: &str, want: &str) -> Result<(), String> {
    settings::write(key, want)?;
    let got = wait_for(key, want)?;
    if got == want {
        return Ok(());
    }
    let (kind, _) = settings::split(key).ok_or("unknown setting")?;
    Err(format!("Windows kept it at {}. Another app may have changed it straight back.", (kind.show)(&got)))
}

fn put_back(t: &Trial, was_saved: bool) -> Result<(), String> {
    if is_mode(&t.key) && was_saved {
        let _ = display::back_to_saved();
        if wait_for(&t.key, &t.old).as_deref() == Ok(t.old.as_str()) {
            return Ok(());
        }
    }
    change(&t.key, &t.old)
}

// What a setting is now. A change from a moment ago gets the time to show up first.
fn now_at(e: &Entry) -> Result<String, String> {
    if (0..=JUST_NOW).contains(&(now() - e.at)) {
        wait_for(&e.key, &e.new)
    } else {
        settings::read_one(&e.key)
    }
}

impl<F: Fn(Picture)> Worker<F> {
    fn problem(&mut self, what: &str, e: &str) {
        log_problem(&self.dir, what, e);
    }

    fn tell(&mut self, kind: &'static settings::Kind, before: String, e: &str) {
        self.problem(kind.id, e);
        self.notice = Some(format!("{before} {}", settings::plain(e)));
        self.notice_link = if settings::is_raw(e) { kind.link } else { "" };
    }

    fn save(&mut self) {
        if let Err(e) = self.store.save() {
            self.problem("history", &e.to_string());
        }
    }

    fn read(&mut self, slow: bool) {
        self.read_these(|k| k.slow == slow);
    }

    // Asking a screen for its brightness is the one slow thing that shouldn't happen on every change.
    fn read_lists(&mut self) {
        self.read_these(|k| k.slow && k.id != "brightness");
    }

    fn read_kind(&mut self, id: &str) {
        self.read_these(|k| k.id == id);
    }

    fn read_these(&mut self, which: impl Fn(&settings::Kind) -> bool) {
        for kind in settings::kinds().filter(|k| which(k)) {
            match settings::read(kind) {
                Ok(new) => {
                    self.values.retain(|v| v.kind.id != kind.id);
                    self.values.extend(new);
                }
                Err(e) => self.problem(kind.id, &e),
            }
        }
        let order = |id: &str| settings::kinds().position(|k| k.id == id);
        self.values.sort_by_key(|v| order(v.kind.id));
    }

    fn log(&mut self, by: By, which: impl Fn(&str) -> bool) {
        let seen: Vec<Seen> = self.values.iter().filter(|v| !self.held.contains(&v.key) && which(&v.key)).map(seen).collect();
        if self.store.see(seen, by, now()) {
            self.save();
        }
    }

    fn send(&mut self) {
        (self.show)(Picture {
            values: self.values.iter().map(shown).collect(),
            screens: display::screens().unwrap_or_default(),
            entries: listed(self.store.entries(), self.store.prefs().levels),
            prefs: self.store.prefs(),
            pins: self.store.pins().cloned(),
            ask: self.ask.clone(),
            notice_link: std::mem::take(&mut self.notice_link),
            notice: self.notice.take(),
            beat: self.beat,
        });
    }

    fn hold(&mut self, key: &str, on: bool) {
        let keys: Vec<String> = self.values.iter().map(|v| v.key.clone()).filter(|k| related(k, key)).collect();
        for k in keys {
            if on {
                self.held.insert(k);
            } else {
                self.held.remove(&k);
            }
        }
    }

    fn refresh(&mut self, key: &str) {
        let slow = settings::split(key).is_some_and(|(k, _)| k.slow);
        self.read(false);
        if let (true, Some((kind, _))) = (slow, settings::split(key)) {
            self.read_kind(kind.id);
        }
    }

    fn set(&mut self, key: &str, want: &str, undo: Option<i32>) {
        let Some((kind, _)) = settings::split(key) else { return };
        self.beat += 1;
        let old = match settings::read_one(key) {
            Ok(v) => v,
            Err(e) => {
                self.held.remove(key);
                self.tell(kind, format!("{} wasn't changed.", kind.name), &e);
                return;
            }
        };
        if old == want && !self.held.contains(key) {
            return;
        }
        self.hold(key, true);
        let trial = Trial { key: key.into(), old, new: want.into() };
        let was_saved = kind.ask && display::saved();
        if kind.ask {
            self.store.set_trial(Some(trial.clone()));
            self.save();
        }
        match change(key, want) {
            Ok(()) if kind.ask => {
                self.ask = Some(Ask::Keep { name: kind.name.into(), text: (kind.show)(want) });
                self.trying = Some(Trying { trial, until: Instant::now() + TRY_FOR, was_saved, undo });
                self.refresh(key);
            }
            result => {
                if let Err(e) = &result {
                    self.tell(kind, format!("{} wasn't changed.", kind.name), e);
                    if kind.ask {
                        let _ = put_back(&trial, was_saved);
                        self.store.set_trial(None);
                        self.save();
                    }
                }
                self.refresh(key);
                self.settle(key, if result.is_ok() { undo } else { None });
            }
        }
    }

    fn settle(&mut self, key: &str, undo: Option<i32>) {
        self.hold(key, false);
        let key = key.to_string();
        if let Some(id) = undo {
            self.store.mark_undone(id);
            let seen: Vec<Seen> = self.values.iter().filter(|v| v.key == key).map(seen).collect();
            self.store.accept(seen);
            self.save();
        }
        if let Some(screen) = key.strip_prefix("orientation|") {
            // Turning a screen swaps its width and height, which isn't a second change.
            let size = format!("resolution|{screen}");
            let seen: Vec<Seen> = self.values.iter().filter(|v| v.key == size).map(seen).collect();
            self.store.accept(seen);
        }
        if key.starts_with("main_screen|") {
            // The other screens are placed around the main one, so they move along with it.
            let seen: Vec<Seen> = self.values.iter().filter(|v| v.key.starts_with("position|")).map(seen).collect();
            self.store.accept(seen);
        }
        // What came along goes first, so the last change is the one that was asked for.
        self.log(By::Rivoli, |k| k != key && related(k, &key));
        self.log(By::Rivoli, |k| k == key);
    }

    fn finish(&mut self, keep: bool) {
        let Some(t) = self.trying.take() else { return };
        self.ask = None;
        self.beat += 1;
        let done = if keep {
            if is_mode(&t.trial.key) {
                display::keep()
            } else {
                Ok(())
            }
        } else {
            put_back(&t.trial, t.was_saved)
        };
        if let Err(e) = done {
            let before = if keep { "It works now, but Windows may forget it." } else { "It couldn't be put back." };
            if let Some((kind, _)) = settings::split(&t.trial.key) {
                self.tell(kind, before.into(), &e);
            }
        }
        self.store.set_trial(None);
        self.save();
        self.refresh(&t.trial.key);
        self.settle(&t.trial.key, t.undo.filter(|_| keep));
    }

    fn undo(&mut self, id: i32, sure: bool) {
        let Some(e) = self.store.entry(id).cloned() else { return };
        match now_at(&e) {
            Err(why) => {
                if let Some((kind, _)) = settings::split(&e.key) {
                    self.tell(kind, format!("{} can't be put back.", e.name), &why);
                }
            }
            Ok(now) if now == e.old => {
                self.store.mark_undone(id);
                self.save();
            }
            Ok(now) if now != e.new && !sure => {
                let text = settings::split(&e.key).map_or(now.clone(), |(k, _)| (k.show)(&now));
                self.again = Some(id);
                self.ask = Some(Ask::Again { name: e.name, now: text, old: e.old_text });
            }
            Ok(_) => self.set(&e.key, &e.old, Some(id)),
        }
    }

    fn undo_last(&mut self) {
        if let Some(e) = self.store.entries().iter().rev().find(|e| e.by == By::Rivoli && !e.undone && e.at >= self.began) {
            let _ = now_at(e);
        }
        let Some(e) = last_made(self.store.entries(), self.began, |key| settings::read_one(key).ok()).cloned() else {
            self.notice = Some("There's nothing left to undo from this time.".into());
            return;
        };
        self.undo(e.id, false);
        let other = self.pairs.iter().find(|p| p.contains(&e.id)).map(|p| if p[0] == e.id { p[1] } else { p[0] });
        let other = other.and_then(|id| self.store.entry(id)).filter(|o| !o.undone && settings::read_one(&o.key).as_ref() == Ok(&o.new)).map(|o| o.id);
        if let Some(id) = other {
            self.undo(id, false);
        }
        if self.ask.is_none() && self.notice.is_none() && self.store.entry(e.id).is_some_and(|e| e.undone) {
            let name = if other.is_some() { "Dark mode" } else { &e.name };
            self.notice = Some(format!("{name} is back to {}.", e.old_text));
        }
    }

    fn set_all(&mut self, all: Vec<(String, String)>) {
        let dark = all.len() == 2 && all.iter().all(|s| ["app_dark|", "system_dark|"].contains(&s.0.as_str()));
        let before = self.store.entries().iter().map(|e| e.id).max().unwrap_or(0);
        for (key, value) in all {
            if self.trying.is_none() {
                self.set(&key, &value, None);
            }
        }
        let new: Vec<i32> = self.store.entries().iter().map(|e| e.id).filter(|id| *id > before).collect();
        if let (true, Ok(pair)) = (dark, new.try_into()) {
            self.pairs.push(pair);
        }
    }

    // While a change is being tried, the rest is still settling and may all go back.
    fn log_others(&mut self) {
        if self.trying.is_none() {
            self.log(By::Outside, |_| true);
        }
    }

    fn undo_all(&mut self, ids: &[i32]) {
        self.read(false);
        let slow: HashSet<&str> = self.store.entries().iter().filter(|e| ids.contains(&e.id)).filter_map(|e| settings::split(&e.key)).filter(|(k, _)| k.slow).map(|(k, _)| k.id).collect();
        self.read_these(|k| slow.contains(k.id));
        let all = all_back(self.store.entries(), ids, |key| self.values.iter().find(|v| v.key == key).map(|v| v.value.as_str()));
        for b in all {
            self.set(&b.key, &b.want, b.ids.last().copied());
            if settings::read_one(&b.key).as_deref() == Ok(b.want.as_str()) {
                b.ids.iter().for_each(|id| self.store.mark_undone(*id));
            }
        }
        self.save();
    }

    fn answer(&mut self, yes: bool) {
        if self.trying.is_some() {
            return self.finish(yes);
        }
        let ask = self.ask.take();
        let again = self.again.take();
        if !yes {
            return;
        }
        match (ask, again) {
            (Some(Ask::Again { .. }), Some(id)) => self.undo(id, true),
            (Some(Ask::All(ids)), _) => self.undo_all(&ids),
            (Some(Ask::Clear), _) => {
                self.store.clear();
                self.save();
            }
            _ => {}
        }
    }
}

impl<F: Fn(Picture)> Worker<F> {
    fn begin(&mut self) {
        if let Some(t) = self.store.trial().cloned() {
            if settings::read_one(&t.key).as_deref() == Ok(t.new.as_str()) && put_back(&t, true).is_ok() {
                self.notice = Some("Rivoli closed before you kept a screen change, so it was put back.".into());
            }
            self.store.set_trial(None);
        }
        self.read(false);
        self.log(By::Away, |_| true);
        self.send();
        self.read(true);
        self.log(By::Away, |_| true);
        self.after_an_update();
        self.send();
    }

    fn after_an_update(&mut self) {
        let build = settings::about::build();
        let before = self.store.windows().map(String::from);
        if before.as_ref() == Some(&build) {
            return;
        }
        self.store.set_windows(build.clone());
        self.save();
        let new = self.store.entries().iter().filter(|e| e.by == By::Away && e.at >= self.began);
        let keys: HashSet<&str> = new.filter(|e| settings::split(&e.key).is_some_and(|(k, _)| !k.level)).map(|e| e.key.as_str()).collect();
        if let (Some(_), Some(text)) = (before, updated(&build, keys.len())) {
            self.notice = Some(text);
            self.notice_link = "page:history";
        }
    }

    fn run(&mut self, inbox: Receiver<Do>) {
        let mut queue: VecDeque<Do> = VecDeque::new();
        let (mut glance, mut quiet, mut first): (Option<Instant>, Option<Instant>, Option<Instant>) = (None, None, None);
        loop {
            let next = [glance, quiet, self.trying.as_ref().map(|t| t.until)].into_iter().flatten().min();
            let what = match (queue.pop_front(), next) {
                (Some(d), _) => Some(d),
                (None, None) => match inbox.recv() {
                    Ok(d) => Some(d),
                    Err(_) => return,
                },
                (None, Some(t)) => match inbox.recv_timeout(t.saturating_duration_since(Instant::now())) {
                    Ok(d) => Some(d),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                },
            };
            queue.extend(inbox.try_iter());
            match what {
                Some(Do::Changed) => {
                    let t = Instant::now();
                    glance.get_or_insert(t + GLANCE);
                    let from = *first.get_or_insert(t);
                    quiet = Some((t + SETTLE).min(from + LONGEST));
                }
                Some(Do::Slide(key, value)) => {
                    let newer = queue.iter().any(|d| matches!(d, Do::Slide(k, _) if *k == key) || matches!(d, Do::Set(all) if all.iter().any(|s| s.0 == key)));
                    if !newer {
                        self.held.insert(key.clone());
                        let _ = settings::write(&key, &value);
                    }
                }
                Some(Do::Set(all)) => {
                    self.set_all(all);
                    self.send();
                }
                Some(Do::Undo(id)) => {
                    if self.trying.is_none() {
                        self.undo(id, false);
                    }
                    self.send();
                }
                Some(Do::UndoLast) => {
                    if self.trying.is_none() && self.ask.is_none() {
                        self.undo_last();
                    }
                    self.send();
                }
                Some(Do::UndoAll(ids)) => {
                    if self.trying.is_none() {
                        self.ask = Some(Ask::All(ids));
                    }
                    self.send();
                }
                Some(Do::Answer(yes)) => {
                    self.answer(yes);
                    quiet.get_or_insert(Instant::now() + SETTLE);
                    self.send();
                }
                Some(Do::Prefs(p)) => {
                    self.store.set_prefs(p);
                    self.save();
                    self.send();
                }
                Some(Do::Pins(pins)) => {
                    self.store.set_pins(pins);
                    self.save();
                    self.send();
                }
                Some(Do::Clear) => {
                    if self.trying.is_none() {
                        self.ask = Some(Ask::Clear);
                    }
                    self.send();
                }
                Some(Do::Look(screens)) => {
                    self.read_lists();
                    if screens {
                        self.read_kind("brightness");
                    }
                    self.log_others();
                    self.send();
                }
                Some(Do::Stop(done)) => {
                    self.finish(false);
                    let _ = done.send(());
                    return;
                }
                None => {}
            }
            let t = Instant::now();
            if self.trying.as_ref().is_some_and(|x| x.until <= t) {
                self.finish(false);
                quiet.get_or_insert(t + SETTLE);
                self.send();
            }
            if glance.is_some_and(|g| g <= t) {
                glance = None;
                self.read(false);
                self.send();
            }
            if quiet.is_some_and(|q| q <= t) {
                (quiet, first) = (None, None);
                self.read(false);
                self.read_lists();
                self.log_others();
                self.send();
            }
        }
    }
}

pub fn start(dir: PathBuf, inbox: Receiver<Do>, tell: Sender<Do>, show: impl Fn(Picture) + Send + 'static) {
    std::thread::spawn(move || {
        settings::start_thread();
        let mut w = Worker {
            store: Store::open(dir.clone()),
            dir,
            values: vec![],
            held: HashSet::new(),
            trying: None,
            pairs: vec![],
            ask: None,
            again: None,
            notice: None,
            notice_link: "",
            beat: 0,
            began: now(),
            show,
        };
        w.store.fold(slides);
        w.begin();
        let tell = std::sync::Mutex::new(tell);
        settings::watch(move || {
            if let Ok(t) = tell.lock() {
                let _ = t.send(Do::Changed);
            }
        });
        w.run(inbox);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undoes_only_what_was_made_here_and_now() {
        let made = |id, by, at, new: &str, undone| Entry {
            id,
            at,
            by,
            key: format!("k{id}|"),
            name: String::new(),
            place: String::new(),
            old: "a".into(),
            new: new.into(),
            old_text: String::new(),
            new_text: String::new(),
            undone,
        };
        let now = |_: &str| Some("b".to_string());
        let mut all = vec![made(1, By::Rivoli, 5, "b", false), made(2, By::Rivoli, 11, "b", false), made(3, By::Rivoli, 12, "c", false), made(4, By::Rivoli, 13, "b", true), made(5, By::Outside, 14, "b", false)];
        assert_eq!(last_made(&all, 10, now).map(|e| e.id), Some(2));
        all[1].undone = true;
        assert_eq!(last_made(&all, 10, now), None);
    }

    #[test]
    fn speaks_up_after_an_update_only_when_something_changed() {
        assert_eq!(updated("26300.1", 0), None);
        assert!(updated("26300.1", 1).unwrap().contains("one setting"));
        assert!(updated("26300.1", 4).unwrap().contains("4 settings"));
    }

    #[test]
    fn undoes_a_day_at_once() {
        let made = |id, key: &str, old: &str, new: &str, undone| Entry {
            id,
            at: 0,
            by: By::Outside,
            key: key.into(),
            name: String::new(),
            place: String::new(),
            old: old.into(),
            new: new.into(),
            old_text: String::new(),
            new_text: String::new(),
            undone,
        };
        let entries = [
            made(1, "scroll_lines|", "3", "5", false),
            made(2, "app_dark|", "off", "on", false),
            made(3, "scroll_lines|", "5", "9", false),
            made(4, "snap|", "off", "on", false),
            made(5, "dev_mode|", "off", "on", false),
            made(6, "resolution|x", "1x1", "2x2", false),
            made(7, "file_ext|", "on", "off", true),
            made(8, "tips|", "on", "off", false),
        ];
        let now = |key: &str| Some(if key.starts_with("scroll") { "9" } else if key.starts_with("snap") { "off" } else if key.starts_with("resolution") { "2x2" } else { "on" });
        let all = all_back(&entries, &[1, 2, 3, 4, 5, 6, 7], now);
        let all: Vec<_> = all.iter().map(|b| (b.key.as_str(), b.want.as_str(), b.ids.clone())).collect();
        assert_eq!(all, [("scroll_lines|", "3", vec![1, 3]), ("app_dark|", "off", vec![2])]);

        let there_and_back = [made(1, "tips|", "on", "off", false), made(2, "tips|", "off", "on", false)];
        assert!(all_back(&there_and_back, &[1, 2], |_| Some("on")).is_empty());
        let mixed = [made(1, "volume|x", "20", "30", false), made(2, "tips|", "on", "off", false)];
        assert_eq!(listed(&mixed, false).iter().map(|e| e.id).collect::<Vec<_>>(), [2]);
        assert_eq!(listed(&mixed, true).len(), 2);
    }

    use std::sync::mpsc::channel;
    use std::sync::Mutex;
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::System::Registry::*;

    static ONE: Mutex<()> = Mutex::new(());
    const DARK: [&str; 2] = ["app_dark|", "system_dark|"];

    // Points this process at an empty registry, so nothing here reaches the real settings.
    struct Pretend(HKEY, HSTRING);

    impl Pretend {
        fn new() -> Pretend {
            let (mut k, at) = (HKEY::default(), HSTRING::from(format!(r"Software\Rivoli-test-{}", std::process::id())));
            unsafe {
                RegCreateKeyExW(HKEY_CURRENT_USER, &at, None, None, REG_OPTION_NON_VOLATILE, KEY_ALL_ACCESS, None, &mut k, None).ok().unwrap();
                RegOverridePredefKey(HKEY_CURRENT_USER, Some(k)).ok().unwrap();
            }
            let p = Pretend(k, at);
            assert!(settings::read_one("app_dark|").is_err(), "still the real registry");
            p
        }
    }

    impl Drop for Pretend {
        fn drop(&mut self) {
            unsafe {
                let _ = RegOverridePredefKey(HKEY_CURRENT_USER, None);
                let _ = RegDeleteTreeW(self.0, PCWSTR::null());
                let _ = RegCloseKey(self.0);
                let _ = RegDeleteKeyW(HKEY_CURRENT_USER, &self.1);
            }
        }
    }

    fn worker(name: &str) -> Worker<impl Fn(Picture)> {
        settings::start_thread();
        let dir = std::env::temp_dir().join(format!("rivoli-work-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open(dir.clone());
        Worker { dir, store, values: vec![], held: HashSet::new(), trying: None, pairs: vec![], ask: None, again: None, notice: None, notice_link: "", beat: 0, began: now(), show: |_| {} }
    }

    fn send<F: Fn(Picture)>(w: &mut Worker<F>, all: Vec<Do>) {
        let (tell, inbox) = channel();
        all.into_iter().for_each(|d| tell.send(d).unwrap());
        drop(tell);
        w.run(inbox);
    }

    fn value(key: &str, value: &str) -> Value {
        Value { kind: settings::split(key).unwrap().0, key: key.into(), place: String::new(), value: value.into() }
    }

    fn remember<F: Fn(Picture)>(w: &mut Worker<F>) {
        let all = w.values.iter().map(seen).collect();
        w.store.accept(all);
    }

    #[test]
    fn one_press_undoes_all_of_dark_mode() {
        let _one = ONE.lock();
        let _p = Pretend::new();
        let mut w = worker("dark");
        DARK.iter().for_each(|k| settings::write(k, "off").unwrap());
        w.read(false);
        remember(&mut w);
        send(&mut w, vec![Do::Set(DARK.map(|k| (k.into(), "on".into())).to_vec())]);
        assert_eq!(DARK.map(|k| settings::read_one(k).unwrap()), ["on", "on"]);
        send(&mut w, vec![Do::UndoLast]);
        assert_eq!(DARK.map(|k| settings::read_one(k).unwrap()), ["off", "off"]);
        assert!(w.store.entries().len() == 2 && w.store.entries().iter().all(|e| e.undone));
        let _ = std::fs::remove_dir_all(&w.dir);
    }

    #[test]
    fn undoing_a_day_leaves_newer_changes_alone() {
        let _one = ONE.lock();
        let _p = Pretend::new();
        let mut w = worker("stale");
        let key = "access|webcam";
        settings::write(key, "on").unwrap();
        w.read_kind("access");
        remember(&mut w);
        for v in ["off", "on"] {
            send(&mut w, vec![Do::Set(vec![(key.into(), v.into())])]);
        }
        settings::write(key, "off").unwrap();
        w.undo_all(&[2]);
        assert!(!w.store.entry(2).unwrap().undone, "it had moved on since");
        let _ = std::fs::remove_dir_all(&w.dir);
    }

    // Right after a change, Windows can still show something else for a moment, as it does with a background picture.
    fn undone_too_soon(name: &str, how: Do) {
        let _one = ONE.lock();
        let _p = Pretend::new();
        let mut w = worker(name);
        let key = "access|webcam";
        settings::write(key, "on").unwrap();
        w.read_kind("access");
        remember(&mut w);
        send(&mut w, vec![Do::Set(vec![(key.into(), "off".into())])]);
        settings::write(key, "on").unwrap();
        let soon = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            settings::write(key, "off").unwrap();
        });
        send(&mut w, vec![how]);
        soon.join().unwrap();
        assert!(w.store.entry(1).unwrap().undone && w.ask.is_none());
        assert_eq!(settings::read_one(key).unwrap(), "on");
        let _ = std::fs::remove_dir_all(&w.dir);
    }

    #[test]
    fn an_undo_waits_until_the_change_is_there() {
        undone_too_soon("soon", Do::Undo(1));
        undone_too_soon("soon-last", Do::UndoLast);
    }

    #[test]
    fn a_slider_that_went_away_is_let_go() {
        let _one = ONE.lock();
        let mut w = worker("held");
        let key = "refresh_rate|nowhere";
        send(&mut w, vec![Do::Slide(key.into(), "60".into())]);
        send(&mut w, vec![Do::Set(vec![(key.into(), "60".into())])]);
        assert!(w.held.is_empty());
        let _ = std::fs::remove_dir_all(&w.dir);
    }

    #[test]
    fn a_new_size_is_undone_before_the_rate_that_came_with_it() {
        let _one = ONE.lock();
        let mut w = worker("order");
        w.values = vec![value("resolution|x", "2x2"), value("refresh_rate|x", "144")];
        remember(&mut w);
        w.values = vec![value("resolution|x", "4x4"), value("refresh_rate|x", "60")];
        w.settle("resolution|x", None);
        assert_eq!(w.store.entries().last().unwrap().key, "resolution|x");
        let _ = std::fs::remove_dir_all(&w.dir);
    }

    fn trying(name: &str) -> Worker<impl Fn(Picture)> {
        let mut w = worker(name);
        w.values = vec![value("position|x", "left")];
        remember(&mut w);
        w.values = vec![value("position|x", "right")];
        let trial = Trial { key: "main_screen|".into(), old: "a".into(), new: "b".into() };
        w.trying = Some(Trying { trial, until: Instant::now() + Duration::from_secs(600), was_saved: true, undo: None });
        w.ask = Some(Ask::Keep { name: String::new(), text: String::new() });
        w
    }

    #[test]
    fn no_other_question_replaces_the_one_about_a_screen() {
        let _one = ONE.lock();
        let mut w = trying("clear");
        send(&mut w, vec![Do::Clear]);
        assert!(matches!(w.ask, Some(Ask::Keep { .. })));
        let _ = std::fs::remove_dir_all(&w.dir);
    }

    #[test]
    fn screens_that_move_along_are_not_blamed_on_another_app() {
        let _one = ONE.lock();
        let mut w = trying("moved");
        send(&mut w, vec![Do::Look(false)]);
        assert!(w.store.entries().iter().all(|e| !e.key.starts_with("position|")));
        w.trying = None;
        w.settle("main_screen|", None);
        send(&mut w, vec![Do::Look(false)]);
        assert!(w.store.entries().iter().all(|e| !e.key.starts_with("position|")));
        let _ = std::fs::remove_dir_all(&w.dir);
    }
}
