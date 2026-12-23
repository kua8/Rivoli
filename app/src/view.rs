use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use chrono::{DateTime, Datelike, Local, Timelike};
use history::{By, Entry};
use settings::accent::COLOURS;
use settings::faces::{self, Face};
use settings::things::{Act, List, Thing};
use settings::Control;
use slint::{Global, Image, Model, ModelRc, SharedPixelBuffer, SharedString, VecModel};

use crate::pages::{page, Page, Row, PAGES};
use crate::work::{Ask, Picture, Shown};
use crate::*;

const AT_ONCE: usize = 60;
pub const GO: &str = "page:";
pub const RUN: &str = "run:";
pub const FOLDER: &str = "folder";
const DO: &str = "do:";
const ON_HOME: usize = 4;
const MAP: (f32, f32) = (480., 136.);

enum Got {
    Looking,
    Here(Vec<Thing>),
    Failed(String),
}

#[derive(Clone)]
pub struct Job {
    pub list: List,
    pub thing: Thing,
    pub act: Act,
}

#[derive(Default)]
struct Kept {
    things: HashMap<List, Got>,
    busy: Option<String>,
    sure: Option<Job>,
    picture: Option<Picture>,
    page: Option<&'static Page>,
    query: String,
    monitor: usize,
    more: usize,
    lists: HashMap<String, (Vec<SharedString>, ModelRc<SharedString>)>,
    home: Rc<VecModel<Line>>,
    groups: Vec<Rc<VecModel<Line>>>,
    about: Vec<Line>,
    credits: Vec<Line>,
    states: Vec<(&'static str, String)>,
    worn: Option<(u8, Option<u32>)>,
    found: Rc<VecModel<Line>>,
    today: Rc<VecModel<Change>>,
}

#[derive(Default)]
struct Faces {
    known: HashMap<String, Image>,
    wanted: Vec<String>,
}

thread_local!(static FACES: RefCell<Faces> = RefCell::default());

// The app's own icon, or nothing until it has been read.
fn face(key: &str) -> Image {
    if !key.split_once('|').is_some_and(|k| faces::has(k.0)) {
        return Image::default();
    }
    FACES.with_borrow_mut(|f| {
        if let Some(i) = f.known.get(key) {
            return i.clone();
        }
        f.known.insert(key.into(), Image::default());
        f.wanted.push(key.into());
        Image::default()
    })
}

pub fn wanted_faces() -> Vec<String> {
    FACES.with_borrow_mut(|f| std::mem::take(&mut f.wanted))
}

pub fn faced(ui: &App, all: Vec<(String, Face)>) {
    FACES.with_borrow_mut(|f| {
        for (key, x) in all {
            let px = SharedPixelBuffer::clone_from_slice(&x.rgba, x.side, x.side);
            f.known.insert(key, Image::from_rgba8_premultiplied(px));
        }
    });
    show(ui);
}

thread_local!(static KEPT: RefCell<Kept> = RefCell::default());

fn with<T>(f: impl FnOnce(&mut Kept) -> T) -> T {
    KEPT.with_borrow_mut(f)
}

fn icon(id: &str) -> &str {
    match id {
        "orientation" | "main_screen" | "vrr" | "gpu_app" | "windowed_games" => "display",
        "mic_volume" | "microphone" | "mic_app" | "online_speech" => "mic",
        "mic_mute" => "mute",
        "app_volume" => "volume",
        "wallpaper" | "wallpaper_fit" => "image",
        "accent" | "accent_start" | "accent_title" | "accent_auto" | "tailored" => "look",
        "lighting" | "lighting_accent" => "brightness",
        "time_zone" => "globe",
        "clock_format" | "date_format" | "first_day" | "notify_time" | "storage_when" | "clock_seconds" => "clock",
        "clipboard" | "start_files" => "file",
        "autoplay" => "play",
        "printer" | "printer_auto" => "print",
        "storage_sense" | "storage_temp" => "storage",
        "game_mode" | "game_button" => "game",
        "capture_past" | "capture_mouse" | "print_screen" | "camera_app" => "camera",
        "capture_sound" | "notify_sound" => "sound",
        "startup" | "startup_all" => "power",
        "dnd" => "sleep",
        "position" => "resolution",
        _ if id.starts_with("caption") => "text",
        "pause_updates" => "sleep",
        "active_hours" | "auto_time" => "clock",
        "auto_zone" => "globe",
        "remote_desktop" => "system",
        "dev_mode" => "text",
        "long_paths" => "file",
        "airplane" => "plane",
        "hotspot" => "phone",
        "proxy" => "globe",
        "text_size" => "scaling",
        "pointer_size" => "pointer",
        "lock_picture" => "lock",
        "video_hdr" => "hdr",
        "video_better" => "play",
        "usb_errors" | "usb_weak" => "cable",
        "hand" | "pen_show" => "pen",
        "filter" => "look",
        "night" | "night_warm" | "night_when" => "night",
        "wake_lock" => "lock",
        "mono" => "volume",
        "pointer_look" | "touch_show" => "pointer",
        "restart_apps" => "apps",
        "dynamic_lock" => "lock",
        "optional_data" | "ask_feedback" | "activity" => "eye",
        "share_updates" => "update",
        "voice" => "speaker",
        "update_early" => "update",
        "update_metered" => "network",
        "update_notify" => "bell",
        x if x.starts_with("pad_") => "mouse",
        "location_app" => "globe",
        "access" => "lock",
        "mouse_keys" => "mouse",
        "filter_keys" | "toggle_keys" | "key_hints" => "keyboard",
        "caret" => "text",
        "scrollbars" => "resolution",
        "ad_id" | "settings_ads" | "ad_language" | "track_apps" => "eye",
        _ if id.starts_with("search_") || id == "safe_search" || id == "taskbar_search" => "search",
        _ if id.starts_with("notify") || matches!(id, "tips" | "welcome" | "finish_setup") => "bell",
        _ if id.starts_with("taskbar") || id == "end_task" => "taskbar",
        _ if id.starts_with("type_") => "text",
        _ if id.starts_with("start_") || id.starts_with("snap_") || id.starts_with("desktops") || matches!(id, "task_view" | "alt_tab" | "shake") => "windows",
        "pointer_speed" | "pointer_precision" => "pointer",
        "main_button" | "scroll_lines" | "scroll_hover" | "double_click" => "mouse",
        "key_repeat" | "key_delay" => "keyboard",
        "app_dark" | "system_dark" => "night",
        "transparency" => "glass",
        "animations" => "motion",
        "file_ext" => "file",
        "hidden_files" => "eye",
        "taskbar_hide" => "taskbar",
        "snap" => "windows",
        "sleep_after" => "sleep",
        "screen_timeout" => "clock",
        "power_mode" => "power",
        other => other,
    }
}

fn unit(id: &str) -> &'static str {
    match id {
        "volume" | "brightness" | "app_volume" | "mic_volume" | "text_size" | "night_warm" => "%",
        "double_click" => " ms",
        _ => "",
    }
}

fn update<T: Clone + PartialEq + 'static>(model: &VecModel<T>, new: Vec<T>) {
    for (i, item) in new.iter().enumerate() {
        match model.row_data(i) {
            Some(old) if old == *item => {}
            Some(_) => model.set_row_data(i, item.clone()),
            None => model.push(item.clone()),
        }
    }
    while model.row_count() > new.len() {
        model.remove(model.row_count() - 1);
    }
}

fn open_line(name: &str, note: &str, icon: &str, link: &str) -> Line {
    Line { key: link.into(), name: name.into(), note: note.into(), icon: icon.into(), form: Form::Open, high: 1., ..Default::default() }
}

fn page_line(p: &Page, note: &str) -> Line {
    Line { key: format!("{GO}{}", p.id).into(), form: Form::Page, ..open_line(p.name, note, p.icon, "") }
}

fn info(name: &str, text: &str, icon: &str) -> Line {
    Line { text: text.into(), form: Form::Info, ..open_line(name, "", icon, "") }
}

fn button(key: String, name: &str, note: &str, icon: &str, act: &str) -> Line {
    Line { key: key.into(), form: Form::Button, act: act.into(), ..open_line(name, note, icon, "") }
}

fn word(act: Act) -> &'static str {
    match act {
        Act::None => "",
        Act::Uninstall => "Uninstall",
        Act::Join | Act::JoinNew => "Connect",
        Act::Leave => "Disconnect",
        Act::Forget => "Forget",
        Act::Pair => "Pair",
        Act::Unpair => "Remove",
        Act::Explore | Act::Queue => "Open",
        Act::Dial => "Connect",
        Act::HangUp => "Disconnect",
        Act::Server => "Change",
        Act::AddFont | Act::AddApp => "Choose",
        Act::SetClock => "Set",
        Act::AddKeys | Act::AddPrinter | Act::AddVpn => "Add",
        Act::DropFont | Act::DropKeys | Act::DropPrinter | Act::DropVpn | Act::DropLook => "Remove",
        Act::EmptyBin => "Empty",
        Act::Rename => "Rename",
        Act::SyncTime => "Sync",
        Act::Dns => "DNS",
        Act::Install => "Install",
        Act::FeatureOn | Act::SoundOn | Act::CardOn | Act::CameraOn => "Turn on",
        Act::FeatureOff | Act::SoundOff | Act::CardOff | Act::CameraOff => "Turn off",
        Act::Ip => "IP",
        Act::ProductKey => "Change key",
        Act::Recover => "Restart",
        Act::LanguageFirst => "Put first",
        Act::AddLanguage => "Add",
        Act::DropLanguage => "Remove",
        Act::ClearDns => "Clear",
        Act::FixNetwork => "Repair",
        Act::UseTheme | Act::UseLook => "Use",
        Act::SaveLook => "Save",
        Act::Defaults => "Change",
    }
}

// These take a while or bother other devices, so they wait to be asked.
fn by_hand(list: List) -> bool {
    matches!(list, List::Nearby | List::Updates | List::Layouts | List::MoreLanguages | List::Space)
}

fn things(k: &Kept, list: List) -> Vec<Line> {
    let (icon, looking, none) = match list {
        List::Installed => ("apps", "Looking through your apps", "No apps found"),
        List::Networks => ("wifi", "Looking for networks", "No networks in reach"),
        List::Paired => ("bluetooth", "Looking for your devices", "Nothing is paired yet"),
        List::Nearby => ("search", "Looking around, this can take half a minute", "Nothing new in reach"),
        List::Drives => ("storage", "Looking at your drives", "No drives found"),
        List::Updates => ("update", "Asking Microsoft", "Everything is up to date"),
        List::Past => ("check", "Looking back", "Nothing installed yet"),
        List::Vpn => ("shield", "Looking for your VPNs", "No VPN set up in Windows"),
        List::Proxy => ("globe", "Looking", "None set"),
        List::Adapters => ("cable", "Looking at your connections", "Nothing is connected"),
        List::Printers => ("print", "Looking for printers", "No printers"),
        List::Fonts => ("text", "Looking through your fonts", "No fonts found"),
        List::Keyboards => ("keyboard", "Looking for your keyboards", "No keyboards"),
        List::Layouts => ("globe", "Looking for layouts", "You have them all"),
        List::Languages => ("globe", "Looking", "No languages"),
        List::AddApp => ("display", "Looking", ""),
        List::Sounds => ("speaker", "Looking at your sound devices", "No sound devices"),
        List::Cards => ("cable", "Looking at your network adapters", "None found"),
        List::Cameras => ("camera", "Looking for cameras", "No camera is connected"),
        List::Activation => ("check", "Asking Windows", ""),
        List::Recovery => ("update", "Looking", ""),
        List::Themes => ("glass", "Looking for themes", "None found"),
        List::Contrast => ("hdr", "Looking for themes", "None found"),
        List::Looks => ("image", "Looking", ""),
        List::People => ("user", "Looking", "Nobody"),
        List::Usage => ("network", "Adding it up", "Nothing counted yet"),
        List::MoreLanguages => ("globe", "Looking for languages", "You have them all"),
        List::Repair => ("network", "Looking", ""),
        List::Defaults => ("apps", "Looking", ""),
        List::PcName => ("pen", "Looking", "It has no name"),
        List::Clock => ("clock", "Looking", ""),
        List::Features => ("apps", "Asking Windows what it has", "None found"),
        List::Space => ("storage", "Adding it all up, this can take half a minute", "Nothing found"),
    };
    let all = match k.things.get(&list) {
        None if by_hand(list) => {
            let (name, act) = match list {
                List::Nearby => ("Look for devices nearby", "Look"),
                List::Layouts => ("See every layout", "Show"),
                List::MoreLanguages => ("See every language", "Show"),
                List::Space => ("See what takes up space", "Look"),
                _ => ("Look for updates", "Check"),
            };
            return vec![button(format!("{DO}{list:?}|"), name, "", icon, act)];
        }
        None | Some(Got::Looking) => return vec![info(looking, "", icon)],
        Some(Got::Failed(e)) => return vec![Line { note: settings::plain(e).into(), ..button(format!("{DO}{list:?}|"), "That didn't work", "", icon, "Try again") }],
        Some(Got::Here(all)) => all,
    };
    if all.is_empty() {
        return if by_hand(list) { vec![button(format!("{DO}{list:?}|"), none, "", icon, "Look again")] } else { vec![info(none, "", icon)] };
    }
    all.iter()
        .map(|t| {
            let key = format!("{DO}{list:?}|{}", t.id);
            let face = face(&format!("{list:?}|{}", t.id));
            let icon = match t.signal {
                Some(s) => ["wifi0", "wifi1", "wifi2", "wifi3"][(s as usize / 25).min(3)],
                None => icon,
            };
            if t.act == Act::None {
                return Line { face, note: t.note.as_str().into(), ..info(&t.name, "", icon) };
            }
            let on = k.busy.as_ref() == Some(&key);
            Line { on, face, also: word(t.also).into(), ..button(key, &t.name, &t.note, icon, if on { "Working on it" } else { word(t.act) }) }
        })
        .collect()
}

const PARTS: &str = include_str!("../assets/parts.txt");
const LICENSE: &str = include_str!("../../LICENSE");

fn part_line(row: &str) -> Line {
    let mut x = row.split('\t');
    let (name, version, license) = (x.next().unwrap_or_default(), x.next().unwrap_or_default(), x.next().unwrap_or_default());
    Line { note: version.into(), ..info(name, license, "file") }
}

fn about_rivoli(data: &Data) {
    let a = settings::about::about();
    let version = env!("CARGO_PKG_VERSION");
    let own = folder().display().to_string();
    data.set_version(version.into());
    data.set_details(format!("Rivoli {version}\n{}, build {}", a.windows, a.build).into());
    let windows = format!("{}, build {}", a.windows, a.build);
    data.set_copy(ModelRc::new(VecModel::from(vec![
        info("Version", &if settings::portable() { format!("{version}, portable") } else { version.into() }, "update"),
        info("Running on", &windows, "windows"),
        button(FOLDER.into(), "History and saved looks", &own, "file", "Open"),
        page_line(page("skin"), "Eight sets of colors for this window"),
        page_line(page("about"), "Name, processor, memory, Windows version"),
    ])));
    let known = |name: &str, note: &str, license: &str, icon: &str| Line { note: note.into(), ..info(name, license, icon) };
    let count = PARTS.lines().count();
    data.set_credits(ModelRc::new(VecModel::from(vec![
        page_line(page("license"), "Use it, change it and share it, as long as it stays free"),
        known("Slint", "Draws everything you see", "GPL-3.0", "look"),
        known("windows-rs", "Talks to Windows, by Microsoft", "MIT or Apache-2.0", "windows"),
        known("Inter", "The letters, by The Inter Project Authors", "OFL-1.1", "text"),
        page_line(page("credits"), &format!("All {count}, with their licenses")),
    ])));
    let paragraphs = LICENSE.replace("\r\n", "\n");
    let paragraphs = paragraphs.split("\n\n").map(|p| p.lines().map(str::trim).collect::<Vec<_>>().join(" ")).filter(|p| !p.is_empty());
    data.set_license(ModelRc::new(VecModel::from_iter(paragraphs.map(SharedString::from))));
}

pub fn prefs() -> Prefs {
    with(|k| k.picture.as_ref().map(|p| p.prefs)).unwrap_or(Prefs { on: true, levels: false, look: 0, mode: 0, by_hand: false })
}

pub enum News {
    Quiet,
    Looking,
    None,
    Here(String),
    Getting(String, u32),
    Restarting,
    Failed(String, bool),
}

pub fn news(ui: &App, n: News) {
    let data = Data::get(ui);
    let mine = format!("You have {}.", env!("CARGO_PKG_VERSION"));
    let (bar, go, busy, note) = match n {
        News::Quiet => (String::new(), "", false, mine),
        News::Looking => (String::new(), "", true, "Asking GitHub".into()),
        News::None => (String::new(), "", false, format!("{mine} That's the newest one.")),
        News::Here(v) => (format!("Rivoli {v} is here."), "Update", false, format!("{mine} Rivoli {v} is here.")),
        News::Getting(v, n) => (format!("Getting Rivoli {v}, {n}%"), "", true, format!("Getting Rivoli {v}, {n}%")),
        News::Restarting => ("Rivoli closes and comes back new.".into(), "", true, "Rivoli closes and comes back new.".into()),
        News::Failed(why, again) => (if again { why.clone() } else { String::new() }, if again { "Try again" } else { "" }, false, why),
    };
    data.set_news(bar.into());
    data.set_news_go(go.into());
    data.set_news_busy(busy);
    data.set_news_note(note.into());
}

pub fn wear(ui: &App, look: u8, mode: u8, windows_dark: Option<bool>) {
    let own = value("accent|").and_then(|v| u32::from_str_radix(&v.value, 16).ok());
    if with(|k| k.worn.replace((look, own))) != Some((look, own)) {
        looks::wear(ui, look, own);
    }
    Data::get(ui).set_mode(mode as i32);
    let dark = match mode {
        1 => Some(true),
        2 => Some(false),
        _ => windows_dark,
    };
    if let Some(dark) = dark {
        Theme::get(ui).set_dark(dark);
    }
}

pub fn windows_dark() -> Option<bool> {
    value("app_dark|").map(|v| v.value == "on")
}

fn about() -> Vec<Line> {
    let a = settings::about::about();
    [("Windows", a.windows, "windows"), ("Build", a.build, "update"), ("Processor", a.processor, "gear"), ("Memory", a.memory, "apps"), ("Storage", a.disk, "storage")]
        .into_iter()
        .filter(|x| !x.1.is_empty())
        .map(|(name, text, icon)| info(name, &text, icon))
        .collect()
}

fn line(k: &mut Kept, v: &Shown, note: &str, beat: i32) -> Line {
    let guarded = note.is_empty() && settings::kinds().any(|x| x.id == v.id && x.admin) && !is_list(v.id);
    let note = if guarded { "Windows asks for admin rights first" } else { note };
    let mut l = Line {
        key: v.key.as_str().into(),
        name: v.name.into(),
        note: note.into(),
        icon: icon(v.id).into(),
        face: face(&v.key),
        text: v.text.as_str().into(),
        unit: unit(v.id).into(),
        high: 1.,
        beat,
        ..Default::default()
    };
    match &v.control {
        Control::Switch { on, .. } => (l.form, l.on) = (Form::Switch, *on),
        Control::Slide { at, low, high } => (l.form, l.at, l.low, l.high) = (Form::Slider, *at, *low, *high),
        Control::Pick(all) => {
            l.form = Form::Picker;
            l.pick = all.iter().position(|o| o.0 == v.value).map_or(-1, |i| i as i32);
            let names: Vec<SharedString> = all.iter().map(|o| o.1.as_str().into()).collect();
            let same = k.lists.get(&v.key).filter(|x| x.0 == names).map(|x| x.1.clone());
            l.options = same.unwrap_or_else(|| {
                let m = ModelRc::new(VecModel::from(names.clone()));
                k.lists.insert(v.key.clone(), (names, m.clone()));
                m
            });
        }
        Control::Tint => {
            (l.form, l.pick) = (Form::Tint, COLOURS.iter().position(|c| c.0 == v.value).map_or(-1, |i| i as i32));
            l.note = if l.pick < 0 { format!("Your own, {}", v.text) } else { v.text.clone() }.into();
        }
        Control::Picture => {
            (l.form, l.act) = (Form::Button, "Choose".into());
            l.note = v.text.as_str().into();
        }
        Control::Open => return open_line(v.name, note, icon(v.id), v.link),
    }
    l
}

fn is_list(id: &str) -> bool {
    PAGES.iter().flat_map(|p| p.parts).flat_map(|x| x.rows).any(|r| matches!(r, Row::All(x) if *x == id))
}

fn spot_icon(id: &str, key: &str) -> Option<&'static str> {
    if id != "access" {
        return None;
    }
    Some(match key.split_once('|')?.1 {
        "location" => "globe",
        "webcam" => "camera",
        "microphone" => "mic",
        "userNotificationListener" => "bell",
        "userAccountInformation" | "contacts" => "user",
        "appointments" | "userDataTasks" => "clock",
        "phoneCall" | "phoneCallHistory" => "phone",
        "email" | "chat" => "text",
        "radios" => "wifi",
        "bluetoothSync" => "bluetooth",
        "appDiagnostics" => "about",
        "musicLibrary" => "sound",
        "picturesLibrary" => "image",
        "videosLibrary" => "play",
        "graphicsCaptureWithoutBorder" | "graphicsCaptureProgrammatic" => "display",
        "systemAIModels" => "pen",
        _ => "file",
    })
}

fn spot_line(k: &mut Kept, v: &Shown, note: &str, beat: i32) -> Line {
    let mut l = line(k, v, note, beat);
    l.name = v.place.as_str().into();
    if let Some(i) = spot_icon(v.id, &v.key) {
        l.icon = i.into();
    }
    l
}

fn count(n: usize, one: &str, many: &str) -> String {
    const WORDS: [&str; 10] = ["No", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine"];
    let n_text = WORDS.get(n).map_or(n.to_string(), |w| w.to_string());
    format!("{n_text} {}", if n == 1 { one } else { many })
}

fn local(at: i64) -> DateTime<Local> {
    DateTime::from_timestamp(at, 0).unwrap_or_default().with_timezone(&Local)
}

fn day_name(day: DateTime<Local>, today: DateTime<Local>) -> String {
    match (today.date_naive() - day.date_naive()).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        _ if day.year() == today.year() => day.format("%A, %-d %B").to_string(),
        _ => day.format("%-d %B %Y").to_string(),
    }
}

fn change(e: &Entry, values: &[Shown]) -> Change {
    let id = e.key.split('|').next().unwrap_or_default();
    let now = values.iter().find(|v| v.key == e.key);
    let state = if e.undone {
        "Put back"
    } else if now.is_none() {
        "Not connected"
    } else if now.is_some_and(|v| v.value == e.old) {
        "Already back"
    } else {
        ""
    };
    let who = match e.by {
        By::Rivoli => "Changed here",
        By::Outside => "Changed outside the app",
        By::Away => "Changed since last time",
    };
    let short = match e.by {
        By::Rivoli => "Here",
        By::Outside => "Outside",
        By::Away => "While closed",
    };
    let t = local(e.at);
    Change {
        by_short: short.into(),
        id: e.id,
        name: e.name.as_str().into(),
        place: e.place.as_str().into(),
        icon: icon(id).into(),
        face: face(&e.key),
        old: e.old_text.as_str().into(),
        new: e.new_text.as_str().into(),
        time: if e.by == By::Away { SharedString::new() } else { win::clock(t.hour(), t.minute()).into() },
        by: if e.place.is_empty() { who.into() } else { format!("{who} · {}", e.place).into() },
        mine: e.by == By::Rivoli,
        undo: state.is_empty(),
        state: state.into(),
    }
}

fn fits(query: &str, name: &str, words: &str) -> Option<u8> {
    let (query, name) = (query.to_lowercase(), name.to_lowercase());
    let has = |hay: &str, q: &str| hay.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(q));
    let asked: Vec<&str> = query.split(|c: char| !c.is_alphanumeric()).filter(|q| !q.is_empty()).collect();
    if asked.is_empty() || !asked.iter().all(|q| has(&name, q) || has(words, q)) {
        return None;
    }
    Some(if name.starts_with(query.trim()) {
        0
    } else if asked.iter().all(|q| has(&name, q)) {
        1
    } else {
        2
    })
}

fn find(k: &mut Kept, p: &Picture) -> Vec<Line> {
    let query = k.query.clone();
    let mut hits: Vec<(u8, Line)> = vec![];
    for v in &p.values {
        if is_list(v.id) {
            if let Some(rank) = fits(&query, &v.place, &format!("{} {}", v.name.to_lowercase(), v.words)) {
                hits.push((rank + (rank == 2) as u8, spot_line(k, v, v.name, p.beat)));
            }
        } else if let Some(rank) = fits(&query, v.name, v.words) {
            hits.push((rank, line(k, v, &v.place, p.beat)));
        }
    }
    for p in PAGES {
        if let Some(rank) = fits(&query, p.name, p.words) {
            hits.insert(0, (rank.min(1), page_line(p, page(p.up).name.trim_start_matches("Home"))));
        }
        for row in p.parts.iter().flat_map(|x| x.rows) {
            if let Row::Run(name, _, icon, file, words) = row {
                hits.extend(fits(&query, name, words).map(|r| (r, run_line(name, p.name, icon, file))));
            }
            let Row::Win(name, _, icon, link, words) = row else { continue };
            if let (Some(rank), false) = (fits(&query, name, words), hits.iter().any(|h| h.1.key == *link && h.1.name == *name)) {
                hits.push((rank, open_line(name, p.name, icon, link)));
            }
        }
    }
    hits.sort_by_key(|h| h.0);
    hits.truncate(12);
    hits.into_iter().map(|h| h.1).collect()
}

fn run_line(name: &str, note: &str, icon: &str, file: &str) -> Line {
    Line { form: Form::Run, ..open_line(name, note, icon, &format!("{RUN}{file}")) }
}

fn home(k: &mut Kept, p: &Picture) -> Vec<Line> {
    let main = p.screens.first().map(|s| s.path.clone()).unwrap_or_default();
    let mut out = vec![];
    for id in ["brightness", "volume", "app_dark", "refresh_rate"] {
        let on_screen = matches!(id, "brightness" | "refresh_rate");
        let Some(v) = p.values.iter().find(|v| v.id == id && (!on_screen || v.key.ends_with(&main))) else { continue };
        let mut l = line(k, v, &v.place, p.beat);
        if id == "app_dark" {
            (l.key, l.name, l.note) = (DARK.into(), "Dark mode".into(), "Apps and the taskbar".into());
        }
        out.push(l);
    }
    out
}

fn rows(k: &mut Kept, p: &Picture, rows: &[Row]) -> Vec<Line> {
    let screen = p.screens.get(k.monitor).map(|s| s.path.clone()).unwrap_or_default();
    let mut out = vec![];
    for row in rows {
        match row {
            Row::Page(id) => {
                let to = page(id);
                let note = match *id {
                    "display" => "Brightness, resolution, refresh rate, HDR",
                    "sound" => "Speaker, microphone, volume of each app",
                    "notifications" => "Alerts from apps and Windows",
                    "storage" => "Drives and cleaning up",
                    "taskbar" => "Search, clock, alignment, buttons",
                    "start" => "What the menu shows",
                    "installed" => "See them all, uninstall any",
                    "startup" => "Apps that start with Windows",
                    "captions" => "Color, size and font of subtitles",
                    "languages" => "The ones apps try, in order",
                    "features" => "Turn extra parts of Windows on or off",
                    "fonts" => "See them all, add your own",
                    "video" => "HDR and sharper video",
                    "keyboards" => "German, US and 200 more",
                    "permissions" => "Camera, microphone, location and more",
                    "power" => "Power mode, screen and sleep",
                    "multitasking" => "Snapping, desktops, Alt+Tab",
                    "themes" => "Windows themes, contrast and your saved looks",
                    "skin" => "Colors of this window",
                    "about" => "Name, processor, memory, Windows version",
                    "mouse" => "Pointer speed, buttons, scrolling",
                    "keyboard" => "Key repeat, typing help, special keys",
                    _ => "",
                };
                out.push(page_line(to, note));
            }
            Row::Win(name, note, icon, link, _) => {
                let is = k.states.iter().find(|s| s.0 == *link).map(|s| s.1.as_str());
                out.push(open_line(name, is.unwrap_or(note), icon, link));
            }
            Row::Run(name, note, icon, file, _) => out.push(run_line(name, note, icon, file)),
            Row::Things(list) => out.extend(things(k, *list)),
            Row::All(id) => {
                for v in p.values.iter().filter(|v| v.id == *id) {
                    out.push(spot_line(k, v, "", p.beat));
                }
            }
            Row::Set(id, note) => {
                let of_screen = |v: &&Shown| !settings::display::KINDS.iter().any(|x| x.id == *id) || v.key.split_once('|').is_some_and(|x| x.1 == screen || x.1.is_empty());
                if let Some(v) = p.values.iter().filter(|v| v.id == *id).find(of_screen) {
                    let note = if note.is_empty() && matches!(*id, "volume" | "mute") { &v.place } else { *note };
                    out.push(line(k, v, note, p.beat));
                }
            }
        }
    }
    if out.is_empty() {
        out.push(match rows.first() {
            Some(Row::Set("microphone", _)) => info("No microphone is plugged in", "", "mic"),
            Some(Row::Set("pad_speed", _)) => info("No touchpad on this PC", "", "mouse"),
            _ => info("Nothing here right now", "", "cross"),
        });
    }
    out
}

fn fill(k: &mut Kept, p: &Picture, data: &Data) {
    let now = k.page.unwrap_or(&PAGES[0]);
    let fresh = data.get_view().id != now.id;
    if fresh {
        k.groups = now.parts.iter().map(|_| Rc::default()).collect();
        if now.id == "about" && k.about.is_empty() {
            k.about = about();
        }
        if now.id == "credits" && k.credits.is_empty() {
            k.credits = PARTS.lines().map(part_line).collect();
        }
    }
    for (i, x) in now.parts.iter().enumerate() {
        let lines = if now.id == "about" && x.rows.is_empty() {
            k.about.clone()
        } else if now.id == "credits" {
            k.credits.clone()
        } else {
            rows(k, p, x.rows)
        };
        update(&k.groups[i], lines);
    }
    let screen = p.screens.get(k.monitor).filter(|_| now.id == "display");
    let up = page(now.up);
    let view = View {
        id: now.id.into(),
        up: if now.up.is_empty() { "" } else { up.id }.into(),
        up_name: if now.up.is_empty() { "" } else { up.name }.into(),
        side: if now.up.is_empty() { now.id } else { up.id }.into(),
        icon: now.icon.into(),
        name: now.name.into(),
        lead: screen.map_or(now.name.into(), |s| s.name.as_str().into()),
        rest: screen.map_or(now.rest.into(), |s| format!("runs at {}\u{a0}×\u{a0}{}, {}\u{a0}Hz.", s.w, s.h, s.hz).into()),
        link: now.link.into(),
    };
    if fresh {
        let parts = now.parts.iter().zip(&k.groups);
        let groups: Vec<Group> = parts.map(|(x, m)| Group { icon: x.icon.into(), title: x.title.into(), note: x.note.into(), lines: m.clone().into() }).collect();
        data.set_groups(ModelRc::new(VecModel::from(groups)));
        data.set_odd(!data.get_odd());
    }
    data.set_view(view);
}

fn map(p: &Picture) -> Vec<Monitor> {
    let left = p.screens.iter().map(|s| s.x).min().unwrap_or(0);
    let top = p.screens.iter().map(|s| s.y).min().unwrap_or(0);
    let wide = p.screens.iter().map(|s| s.x + s.w as i32).max().unwrap_or(1) - left;
    let tall = p.screens.iter().map(|s| s.y + s.h as i32).max().unwrap_or(1) - top;
    let scale = (MAP.0 / wide.max(1) as f32).min(MAP.1 / tall.max(1) as f32);
    let (dx, dy) = ((MAP.0 - wide as f32 * scale) / 2., (MAP.1 - tall as f32 * scale) / 2.);
    p.screens
        .iter()
        .map(|s| Monitor {
            name: s.name.as_str().into(),
            note: if s.main { "Main screen".into() } else { format!("{} × {}", s.w, s.h).into() },
            x: dx + (s.x - left) as f32 * scale + 3.,
            y: dy + (s.y - top) as f32 * scale + 3.,
            w: s.w as f32 * scale - 6.,
            h: s.h as f32 * scale - 6.,
            main: s.main,
        })
        .collect()
}

fn question(ask: &Option<Ask>) -> Question {
    let make = |title: String, note: String, yes: &str, no: &str, seconds: i32| Question {
        open: true,
        title: title.into(),
        note: note.into(),
        yes: yes.into(),
        no: no.into(),
        seconds,
        ..Default::default()
    };
    match ask {
        None => Question { seconds: -1, ..Default::default() },
        Some(Ask::Keep { name, text }) => make("Keep this?".into(), format!("{name} is now {text}. If you do nothing, it goes back by itself."), "Keep it", "Put it back", 15),
        Some(Ask::Again { name, now, old }) => {
            make("It's changed again since.".into(), format!("{name} is now {now}. Do you still want to put back {old}?"), "Put it back", "Leave it", -1)
        }
        Some(Ask::Clear) => make("Clear the history?".into(), "Your settings stay as they are, but you can't undo old changes after this.".into(), "Clear it", "Keep it", -1),
    }
}

fn days(k: &Kept, p: &Picture, today: DateTime<Local>) -> (Vec<Day>, usize) {
    let shown = AT_ONCE * (k.more + 1);
    let mut out: Vec<(String, Vec<Change>)> = vec![];
    for e in p.entries.iter().rev().take(shown) {
        let title = day_name(local(e.at), today);
        if out.last().is_none_or(|d| d.0 != title) {
            out.push((title, vec![]));
        }
        if let Some(d) = out.last_mut() {
            d.1.push(change(e, &p.values));
        }
    }
    let days = out
        .into_iter()
        .map(|(title, items)| Day { title: title.into(), note: count(items.len(), "change", "changes").to_lowercase().into(), items: ModelRc::new(VecModel::from(items)) })
        .collect();
    (days, p.entries.len().saturating_sub(shown))
}

pub fn show(ui: &App) {
    let data = Data::get(ui);
    with(|k| {
        let Some(p) = k.picture.take() else { return };
        k.monitor = k.monitor.min(p.screens.len().saturating_sub(1));

        let lines = home(k, &p);
        update(&k.home, lines);
        fill(k, &p, &data);
        let lines = find(k, &p);
        update(&k.found, lines);

        let today = Local::now();
        let of_today: Vec<&Entry> = p.entries.iter().rev().filter(|e| local(e.at).date_naive() == today.date_naive()).collect();
        let n = of_today.len();
        update(&k.today, of_today.iter().take(ON_HOME).map(|e| change(e, &p.values)).collect());
        data.set_today_more(n.saturating_sub(ON_HOME) as i32);

        let elsewhere = of_today.iter().filter(|e| e.by != By::Rivoli).count();
        let (lead, rest) = if !p.prefs.on {
            ("Your settings,".into(), "without the wait.".into())
        } else if n == 0 {
            ("Nothing changed today,".into(), "and Rivoli is keeping an eye on it.".into())
        } else {
            let rest = match elsewhere {
                0 => "all of them by you, right here.".into(),
                _ if n == 1 => "and it wasn't from here.".into(),
                _ if elsewhere == n => "none of them from here.".into(),
                e => format!("{} of them outside Rivoli.", count(e, "", "").trim().to_lowercase()),
            };
            let rest = if n == 1 && elsewhere == 0 { "by you, right here.".to_string() } else { rest };
            (format!("{} changed today,", count(n, "setting", "settings")), rest)
        };
        data.set_lead(lead.into());
        data.set_rest(rest.into());

        let (list, older) = days(k, &p, today);
        let same = data.get_days().row_count() == list.len()
            && data.get_days().iter().zip(&list).all(|(a, b)| a.title == b.title && a.note == b.note && a.items.iter().eq(b.items.iter()));
        if !same {
            data.set_days(ModelRc::new(VecModel::from(list)));
        }
        data.set_older(older as i32);
        let (lead, rest) = match p.entries.len() {
            0 => ("No changes yet,".into(), "they'll be listed here by day."),
            n => (format!("{} so far,", count(n, "change", "changes")), "each with what it was before."),
        };
        data.set_days_lead(lead.into());
        data.set_days_rest(rest.into());

        let monitors = map(&p);
        if !data.get_monitors().iter().eq(monitors.iter().cloned()) {
            data.set_monitors(ModelRc::new(VecModel::from(monitors)));
        }
        data.set_monitor(k.monitor as i32);

        data.set_keeping(p.prefs.on);
    data.set_news_auto(!p.prefs.by_hand);
        data.set_levels(p.prefs.levels);
        let watched = p.values.len();
        data.set_status(if p.prefs.on { format!("Watching {watched} settings") } else { "The history is off".into() }.into());
        k.picture = Some(p);
    });
    if !cfg!(test) {
        read_faces(ui);
    }
}

pub fn take(ui: &App, p: Picture) {
    let data = Data::get(ui);
    if let Some(n) = &p.notice {
        say(ui, n, p.notice_link);
    }
    let had = with(|k| k.picture.as_ref().and_then(|p| p.ask.clone()));
    if had != p.ask {
        with(|k| k.sure = None);
        data.set_question(question(&p.ask));
    }
    let on = |id: &str| p.values.iter().find(|v| v.id == id).map(|v| v.value == "on");
    let theme = Theme::get(ui);
    let (dark, prefs) = (on("app_dark"), p.prefs);
    if let Some(motion) = on("animations") {
        theme.set_motion(motion);
    }
    with(|k| k.picture = Some(p));
    wear(ui, prefs.look, prefs.mode, dark);
    show(ui);
    data.set_ready(true);
}

pub fn value(key: &str) -> Option<Shown> {
    with(|k| k.picture.as_ref()?.values.iter().find(|v| v.key == key).cloned())
}

pub fn flip_now(key: &str, on: bool) {
    with(|k| {
        for m in [&k.home, &k.found].into_iter().chain(&k.groups) {
            for i in 0..m.row_count() {
                if let Some(mut l) = m.row_data(i).filter(|l| l.key == key) {
                    l.on = on;
                    m.set_row_data(i, l);
                }
            }
        }
    });
}

pub fn turn(ui: &App, id: &str) {
    with(|k| k.page = Some(page(id)));
    show(ui);
}

pub fn wanted() -> Vec<List> {
    with(|k| {
        let rows = k.page.map(|p| p.parts).unwrap_or_default().iter().flat_map(|x| x.rows);
        rows.filter_map(|r| if let Row::Things(l) = r { Some(*l) } else { None }).filter(|l| !by_hand(*l)).collect()
    })
}

pub fn looking(ui: &App, list: List) -> bool {
    let go = with(|k| match k.things.get(&list) {
        Some(Got::Looking) => false,
        // What was there stays on screen until the new list is in.
        Some(Got::Here(all)) if !all.is_empty() => true,
        _ => {
            k.things.insert(list, Got::Looking);
            true
        }
    });
    show(ui);
    go
}

// While the page is open the rows stay where they are, so nothing moves under the mouse.
pub fn again(ui: &App, list: List, all: Vec<Thing>) {
    with(|k| {
        let Some(Got::Here(old)) = k.things.get(&list) else { return };
        let place = |t: &Thing| old.iter().position(|o| o.name == t.name).unwrap_or(old.len());
        let mut all = all;
        all.sort_by_key(place);
        k.things.insert(list, Got::Here(all));
    });
    show(ui);
}

pub fn on_networks() -> bool {
    with(|k| k.busy.is_none() && k.page.is_some_and(|p| p.id == "network") && matches!(k.things.get(&List::Networks), Some(Got::Here(_))))
}

pub fn got(ui: &App, list: List, all: Result<Vec<Thing>, String>) {
    with(|k| k.things.insert(list, all.map_or_else(Got::Failed, Got::Here)));
    show(ui);
}

pub fn has(list: List) -> bool {
    with(|k| matches!(k.things.get(&list), Some(Got::Here(_))))
}

pub fn stated(ui: &App, all: Vec<(&'static str, String)>) {
    with(|k| k.states = all);
    show(ui);
}

pub fn shows_states() -> bool {
    with(|k| k.page.is_some_and(|p| ["accounts", "privacy", "languages", "taskbar"].contains(&p.id)))
}

pub fn say(ui: &App, text: &str, link: &str) {
    let data = Data::get(ui);
    data.set_notice(text.into());
    data.set_notice_link(link.into());
}

// The Windows page that matches the one on screen.
pub fn link() -> &'static str {
    with(|k| k.page.map_or("", |p| p.link))
}

pub fn list_of(key: &str) -> Option<(List, Option<Thing>)> {
    let (name, id) = key.strip_prefix(DO)?.split_once('|')?;
    with(|k| {
        let list = List::ALL.into_iter().find(|l| format!("{l:?}") == name)?;
        let thing = match k.things.get(&list) {
            Some(Got::Here(all)) => all.iter().find(|t| t.id == id).cloned(),
            _ => None,
        };
        Some((list, thing))
    })
}

pub fn ask_first(ui: &App, job: Job) -> Option<Job> {
    let name = &job.thing.name;
    let (title, note, yes) = match job.act {
        Act::Uninstall if job.thing.id.starts_with("p|") => (format!("Uninstall {name}?"), "It goes right away, with its settings. Rivoli can't undo this.", "Uninstall"),
        Act::Uninstall => (format!("Uninstall {name}?"), "Its own uninstaller opens next. Rivoli can't undo this.", "Uninstall"),
        Act::Forget => (format!("Forget {name}?"), "You'll need its password to join again.", "Forget"),
        Act::Unpair => (format!("Remove {name}?"), "You'll need to pair it again to use it.", "Remove"),
        Act::JoinNew => (format!("Join {name}"), "Type its password. Windows keeps it, Rivoli doesn't.", "Connect"),
        Act::Server => ("Proxy server".into(), "Its address and port. Leave it empty to stop using one.", "Save"),
        Act::DropFont => (format!("Remove {name}?"), "Its file goes too. To get it back you'll need to add it again.", "Remove"),
        Act::DropKeys => (format!("Remove {name}?"), "If its language has no other keyboard, Windows removes that language too.", "Remove"),
        Act::SetClock => ("Set the clock".into(), "The date, then the time.", "Set"),
        Act::Rename => ("Name this PC".into(), "Up to 15 letters, numbers and dashes. It changes after a restart.", "Rename"),
        Act::Dns => (format!("DNS for {name}"), "One or two addresses. Leave it empty to use what your router says.", "Save"),
        Act::Install => ("Install this update?".into(), "It downloads and installs now. It can take a while.", "Install"),
        Act::DropLook => (format!("Remove {name}?"), "You can't go back to it after this.", "Remove"),
        Act::DropPrinter => (format!("Remove {name}?"), "To print on it again you'll need to add it.", "Remove"),
        Act::DropVpn => (format!("Remove {name}?"), "Its saved name and password go too.", "Remove"),
        Act::AddVpn => ("Add a VPN".into(), "Its server address. You type your name and password the first time you connect.", "Add"),
        Act::Ip => (
            format!("IP for {name}"),
            "Your address with its size, then your router. Set the DNS after, or names stop working. Leave it empty to get everything by itself.",
            "Save",
        ),
        Act::CardOff => (format!("Turn off {name}?"), "Anything that uses this connection loses it until you turn it on again.", "Turn off"),
        Act::FixNetwork => (
            "Repair the network?".into(),
            "Addresses and DNS you typed in by hand go back to automatic, and some VPN apps may need installing again. Rivoli can't undo this. It finishes with a restart you start yourself.",
            "Repair",
        ),
        Act::Recover => ("Restart into the recovery menu?".into(), "This PC restarts right away. Save your work first.", "Restart"),
        Act::FeatureOff => (format!("Turn off {name}?"), "Apps that need it stop working until you turn it on again.", "Turn off"),
        Act::EmptyBin => ("Empty the Recycle Bin?".into(), "What's in it is gone for good. Rivoli can't undo this.", "Empty"),
        _ => return Some(job),
    };
    let data = Data::get(ui);
    if data.get_question().open {
        return None;
    }
    data.set_secret("".into());
    let hide = job.act == Act::JoinNew;
    let secret = hide || matches!(job.act, Act::Server | Act::Rename | Act::Dns | Act::SetClock | Act::AddVpn | Act::Ip);
    let hint = match job.act {
        Act::Server => "192.168.1.10:8080",
        Act::AddVpn => "vpn.example.com",
        Act::Ip => "192.168.1.50/24, 192.168.1.1",
        Act::Dns => "1.1.1.1, 1.0.0.1",
        Act::Rename => "my-pc",
        Act::SetClock => "2026-12-31 23:59",
        _ => "Password",
    }
    .into();
    data.set_question(Question { open: true, title: title.into(), note: note.into(), yes: yes.into(), no: "Cancel".into(), seconds: -1, secret, hide, hint });
    with(|k| k.sure = Some(job));
    None
}

pub fn sure(ui: &App) -> Option<Job> {
    let job = with(|k| k.sure.take())?;
    Data::get(ui).set_question(question(&None));
    Some(job)
}

pub fn busy(ui: &App, job: Option<&Job>) {
    with(|k| k.busy = job.map(|j| format!("{DO}{:?}|{}", j.list, j.thing.id)));
    show(ui);
}

pub fn look_at(ui: &App, monitor: usize) {
    with(|k| k.monitor = monitor);
    show(ui);
}

pub fn search(text: &str) {
    with(|k| {
        k.query = text.into();
        if let Some(p) = k.picture.take() {
            let lines = find(k, &p);
            update(&k.found, lines);
            k.picture = Some(p);
        }
    });
}

pub fn more(ui: &App) {
    with(|k| k.more += 1);
    show(ui);
}

pub fn prepare(ui: &App) {
    let data = Data::get(ui);
    with(|k| {
        data.set_home(k.home.clone().into());
        data.set_found(k.found.clone().into());
        data.set_today(k.today.clone().into());
    });
    let sides = PAGES.iter().filter(|p| p.up.is_empty()).map(|p| Side { id: p.id.into(), icon: p.icon.into(), name: p.name.into() });
    data.set_sides(ModelRc::new(VecModel::from_iter(sides)));
    data.set_question(question(&None));
    about_rivoli(&data);
    wear(ui, 0, 0, None);
    let tints = COLOURS.iter().map(|c| u32::from_str_radix(c.0, 16).unwrap_or(0) | 0xff00_0000);
    data.set_tints(ModelRc::new(VecModel::from_iter(tints.map(slint::Color::from_argb_encoded))));
    data.set_tint_names(ModelRc::new(VecModel::from_iter(COLOURS.iter().map(|c| SharedString::from(c.1)))));
    Theme::get(ui).on_words(|s| {
        let words: Vec<SharedString> = s.split(' ').filter(|w| !w.is_empty()).map(Into::into).collect();
        ModelRc::new(VecModel::from(words))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_words_find_things() {
        let found = |q: &str| {
            let mut all: Vec<(u8, &str)> = settings::kinds().filter_map(|k| Some((fits(q, k.name, k.words)?, k.name))).collect();
            all.extend(PAGES.iter().filter_map(|p| Some((fits(q, p.name, p.words)?, p.name))));
            for row in PAGES.iter().flat_map(|p| p.parts).flat_map(|x| x.rows) {
                if let Row::Win(name, _, _, _, words) = row {
                    all.extend(fits(q, name, words).map(|r| (r, *name)));
                }
            }
            all.sort_by_key(|a| a.0);
            all.into_iter().map(|a| a.1).collect::<Vec<_>>()
        };
        assert_eq!(found("hz"), ["Refresh rate"]);
        assert!(found("mic")[0].starts_with("Microphone"));
        assert!(found("dark")[0].starts_with("Dark mode"));
        assert_eq!(found("mouse accel"), ["Enhance pointer precision"]);
        assert_eq!(found("wi-fi")[0], "Wi-Fi");
        assert!(found("zzz").is_empty() && found("  ").is_empty() && found("-").is_empty());
    }

    #[test]
    fn every_page_leads_somewhere() {
        let mut shown = vec![];
        for p in PAGES {
            assert!(p.up.is_empty() || PAGES.iter().any(|x| x.id == p.up), "{}", p.id);
            for row in p.parts.iter().flat_map(|x| x.rows) {
                match row {
                    Row::Page(id) => assert!(PAGES.iter().any(|x| x.id == *id), "{id}"),
                    Row::Win(name, _, _, link, _) => assert!(link.starts_with("ms-settings:"), "{name}"),
                    Row::Set(id, _) | Row::All(id) => shown.push(*id),
                    Row::Things(_) => {}
                    Row::Run(name, _, _, file, _) => assert!(win::TOOLS.contains(file), "{name}"),
                }
            }
        }
        for k in settings::kinds() {
            assert!(shown.contains(&k.id), "{} has no page", k.id);
        }
        assert_eq!(shown.len(), settings::kinds().count());
    }
}
