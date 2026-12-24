use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use chrono::{DateTime, Datelike, Local, Timelike};
use history::{By, Entry};
use settings::accent::COLOURS;
use settings::faces::{self, Face};
use settings::things::{Act, List, Thing};
use settings::Control;
use slint::{Global, Image, Model, ModelRc, SharedPixelBuffer, SharedString, VecModel};

use crate::carry;
use crate::pages::{page, Page, Row, PAGES};
use crate::seek::{self, Near, Text};
use crate::words::tr;
use crate::work::{self, Ask, Picture, Shown};
use crate::*;

const AT_ONCE: usize = 60;
pub const GO: &str = "page:";
pub const RUN: &str = "run:";
pub const FOLDER: &str = "folder";
pub const FILE: &str = "file:";
pub const SAVE: &str = "file:save";
pub const LOAD: &str = "file:load";
pub const USE_ALL: &str = "file:all";
const DO: &str = "do:";
const ON_HOME: usize = 4;
const FOUND: usize = 12;
const QUICK: usize = 7;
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
    trail: Vec<&'static str>,
    ahead: Vec<&'static str>,
    query: String,
    monitor: usize,
    more: usize,
    file: Option<carry::File>,
    only: i32,
    one: Option<String>,
    lists: HashMap<String, (Vec<SharedString>, ModelRc<SharedString>)>,
    home: Rc<VecModel<Line>>,
    groups: Vec<Rc<VecModel<Line>>>,
    about: Vec<Line>,
    credits: Vec<Line>,
    states: Vec<(&'static str, String)>,
    worn: Option<(u8, Option<u32>)>,
    found: Rc<VecModel<Line>>,
    quick: Rc<VecModel<Line>>,
    near: Near,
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
        "fixes" => "gear",
        "windows_language" => "windows",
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
    Line { key: link.into(), name: tr(name), note: tr(note), icon: icon.into(), form: Form::Open, high: 1., ..Default::default() }
}

fn page_line(p: &Page, note: &str) -> Line {
    Line { key: format!("{GO}{}", p.id).into(), form: Form::Page, ..open_line(p.name, note, p.icon, "") }
}

fn info(name: &str, text: &str, icon: &str) -> Line {
    Line { text: tr(text), form: Form::Info, ..open_line(name, "", icon, "") }
}

fn button(key: String, name: &str, note: &str, icon: &str, act: &str) -> Line {
    Line { key: key.into(), form: Form::Button, act: tr(act), ..open_line(name, note, icon, "") }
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
        Some(Got::Failed(e)) => return vec![Line { note: tr(&settings::plain(e)), ..button(format!("{DO}{list:?}|"), "That didn't work", "", icon, "Try again") }],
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
            // The names of these are the person's own.
            let own = matches!(list, List::Installed | List::Networks | List::Paired | List::Nearby | List::Vpn | List::Printers | List::People | List::Fonts);
            let name = if own && !t.id.is_empty() { t.name.as_str().into() } else { tr(&t.name) };
            if t.act == Act::None {
                return Line { face, name, note: tr(&t.note), ..info("", "", icon) };
            }
            let on = k.busy.as_ref() == Some(&key);
            Line { on, face, name, also: tr(word(t.also)), ..button(key, "", &t.note, icon, if on { "Working on it" } else { word(t.act) }) }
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
        page_line(page("carry"), "Save your settings, load them on another PC"),
        page_line(page("skin"), "Eight sets of colors for this window"),
        page_line(page("about"), "Name, processor, memory, Windows version"),
    ])));
    let find = tr("Ctrl F");
    let ctrl = find.trim_end_matches('F');
    let key = |name: &str, note: &str, press: &str, icon: &str| Line { note: tr(note), text: press.into(), ..info(name, "", icon) };
    data.set_shortcuts(ModelRc::new(VecModel::from(vec![
        key("Find a setting", "", &find, "search"),
        key("Go back or forward", "A mouse's side buttons do this too", "Alt \u{2190}  Alt \u{2192}", "mouse"),
        key("Open a page from the sidebar", "", &format!("{ctrl}1 \u{2013} 9"), "apps"),
        key("Undo your last change", "", &format!("{ctrl}Z"), "history"),
        key("Close a search or a question", "", "Esc", "cross"),
        key("Move around, then press", "", "Tab, Enter", "pointer"),
    ])));
    let known = |name: &str, note: &str, license: &str, icon: &str| Line { note: tr(note), ..info(name, license, icon) };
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
    with(|k| k.picture.as_ref().map(|p| p.prefs)).unwrap_or(Prefs { on: true, levels: false, look: 0, mode: 0, by_hand: false, language: 0 })
}

pub const UPDATED: &str = concat!("Rivoli is now ", env!("CARGO_PKG_VERSION"), ".");

#[derive(Clone)]
pub enum News {
    Quiet,
    Looking,
    Checking,
    None,
    Here(String),
    Getting(String, u32),
    Restarting,
    Failed(String, bool),
}

pub fn news(ui: &App, n: News) {
    let data = Data::get(ui);
    let mine = format!("You have {}.", env!("CARGO_PKG_VERSION"));
    let (bar, go, busy, note) = match n.clone() {
        News::Quiet => (String::new(), "", false, mine),
        News::Looking => (String::new(), "", true, "Asking GitHub".into()),
        News::Checking => ("Asking GitHub".into(), "", true, "Asking GitHub".into()),
        News::None => (String::new(), "", false, format!("{mine} That's the newest one.")),
        News::Here(v) => (format!("Rivoli {v} is here."), "Update", false, format!("{mine} Rivoli {v} is here.")),
        News::Getting(v, n) => (format!("Getting Rivoli {v}, {n}%"), "", true, format!("Getting Rivoli {v}, {n}%")),
        News::Restarting => ("Rivoli closes and comes back new.".into(), "", true, "Rivoli closes and comes back new.".into()),
        News::Failed(why, again) => (if again { why.clone() } else { String::new() }, if again { "Try again" } else { "" }, false, why),
    };
    if matches!(n, News::Here(_)) && data.get_notice() == tr(UPDATED) {
        data.set_notice("".into());
    }
    data.set_news(tr(&bar));
    data.set_news_go(tr(go));
    data.set_news_busy(busy);
    data.set_news_note(tr(&note));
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
        name: tr(v.name),
        note: tr(note),
        icon: icon(v.id).into(),
        face: face(&v.key),
        text: tr(&v.text),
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
            let names: Vec<SharedString> = all.iter().map(|o| tr(&o.1)).collect();
            let same = k.lists.get(&v.key).filter(|x| x.0 == names).map(|x| x.1.clone());
            l.options = same.unwrap_or_else(|| {
                let m = ModelRc::new(VecModel::from(names.clone()));
                k.lists.insert(v.key.clone(), (names, m.clone()));
                m
            });
        }
        Control::Tint => {
            (l.form, l.pick) = (Form::Tint, COLOURS.iter().position(|c| c.0 == v.value).map_or(-1, |i| i as i32));
            l.note = tr(&if l.pick < 0 { format!("Your own, {}", v.text) } else { v.text.clone() });
        }
        Control::Picture => {
            (l.form, l.act) = (Form::Button, tr("Choose"));
            l.note = tr(&v.text);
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
    l.name = tr(&v.place);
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
    let own = |year| words::day(day.year() as u16, day.month() as u16, day.day() as u16, year);
    match (today.date_naive() - day.date_naive()).num_days() {
        _ if !words::english() => match (today.date_naive() - day.date_naive()).num_days() {
            0 => tr("Today").into(),
            1 => tr("Yesterday").into(),
            _ => own(day.year() != today.year()).unwrap_or_else(|| day.format("%Y-%m-%d").to_string()),
        },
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
        by_short: tr(short),
        id: e.id,
        name: tr(&e.name),
        place: tr(&e.place),
        icon: icon(id).into(),
        face: face(&e.key),
        old: tr(&e.old_text),
        new: tr(&e.new_text),
        time: if e.by == By::Away { SharedString::new() } else { win::clock(t.hour(), t.minute()).into() },
        by: if e.place.is_empty() { tr(who) } else { format!("{} · {}", tr(who), tr(&e.place)).into() },
        mine: e.by == By::Rivoli,
        undo: state.is_empty(),
        state: tr(state),
    }
}

enum Hit<'a> {
    Value(&'a Shown),
    Page(&'static Page),
    Row(&'static Page, &'static Row),
}

fn index<'a>(values: impl Iterator<Item = &'a Shown>, near: &Near) -> (Vec<Text>, Vec<Hit<'a>>) {
    let own = |words: &str| format!("{words} {}", words::search_words(words));
    let (mut texts, mut hits) = (vec![], vec![]);
    for p in PAGES {
        texts.push(Text::new(&[&tr(p.name), p.name, &own(p.words)], "", near.of(p.id)));
        hits.push(Hit::Page(p));
        for row in p.parts.iter().flat_map(|x| x.rows) {
            if let Row::Run(name, _, _, _, words) | Row::Win(name, _, _, _, words) = row {
                texts.push(Text::new(&[&tr(name), name], &own(words), near.of(name)));
                hits.push(Hit::Row(p, row));
            }
        }
    }
    for v in values {
        texts.push(if is_list(v.id) {
            Text::new(&[&v.place], &format!("{} {} {}", tr(v.name), v.name, own(v.words)), &[]).later()
        } else {
            Text::new(&[&tr(v.name), v.name], &own(v.words), near.of(v.id))
        });
        hits.push(Hit::Value(v));
    }
    (texts, hits)
}

fn page_of(id: &str) -> Option<&'static Page> {
    PAGES.iter().find(|p| p.parts.iter().flat_map(|x| x.rows).any(|r| matches!(r, Row::Set(x, _) | Row::All(x) if *x == id)))
}

fn way(p: &Page) -> String {
    let up = page(p.up);
    if p.up.is_empty() || up.id == p.id {
        tr(p.name).into()
    } else {
        format!("{} \u{b7} {}", tr(up.name), tr(p.name))
    }
}

fn find(k: &mut Kept, p: &Picture, query: &str, most: usize, short: bool) -> Vec<Line> {
    let near = std::mem::take(&mut k.near);
    let (texts, hits) = index(p.values.iter(), &near);
    let mut out: Vec<Line> = vec![];
    for (_, i) in seek::rank(query, &near, &texts) {
        let l = match hits[i] {
            Hit::Page(at) => {
                let up = if at.up.is_empty() { "" } else { page(at.up).name };
                page_line(at, up)
            }
            Hit::Row(at, Row::Run(name, _, icon, file, _)) => run_line(name, at.name, icon, file),
            Hit::Row(at, Row::Win(name, _, icon, link, _)) => open_line(name, at.name, icon, link),
            Hit::Row(..) => continue,
            Hit::Value(v) if short => {
                let mut l = if is_list(v.id) { spot_line(k, v, v.name, p.beat) } else { line(k, v, &v.place, p.beat) };
                let here = page_of(v.id).map(way).unwrap_or_default();
                l.note = if v.place.is_empty() || is_list(v.id) { here } else { format!("{here} \u{b7} {}", v.place) }.into();
                (l.key, l.text) = (v.key.as_str().into(), tr(&v.text));
                l
            }
            Hit::Value(v) if is_list(v.id) => spot_line(k, v, v.name, p.beat),
            Hit::Value(v) => line(k, v, &v.place, p.beat),
        };
        if !out.iter().any(|o| o.key == l.key && o.name == l.name) {
            out.push(l);
        }
        if out.len() == most {
            break;
        }
    }
    k.near = near;
    out
}

pub fn seek(text: &str) {
    with(|k| {
        if let Some(p) = k.picture.take() {
            let lines = find(k, &p, text, QUICK, true);
            update(&k.quick, mark(&p, lines));
            k.picture = Some(p);
        }
    });
}

// The page a found setting is on, with its screen picked when it belongs to one.
pub fn place_of(ui: &App, key: &str) -> Option<String> {
    let id = key.split_once('|')?.0;
    let at = page_of(id)?;
    let screen = with(|k| k.picture.as_ref().and_then(|p| p.screens.iter().position(|s| key.ends_with(&s.path))));
    if let (Some(i), "display") = (screen, at.id) {
        look_at(ui, i);
        Data::get(ui).set_monitor(i as i32);
    }
    Some(format!("{GO}{}", at.id))
}

fn run_line(name: &str, note: &str, icon: &str, file: &str) -> Line {
    Line { form: Form::Run, ..open_line(name, note, icon, &format!("{RUN}{file}")) }
}

fn home(k: &mut Kept, p: &Picture) -> Vec<Line> {
    pins(p).iter().filter_map(|key| pinned(k, p, key)).collect()
}

fn pins(p: &Picture) -> Vec<String> {
    let main = p.screens.first().map(|s| s.path.as_str()).unwrap_or_default();
    p.pins.clone().unwrap_or_else(|| vec![format!("brightness|{main}"), "volume|".into(), DARK.into(), format!("refresh_rate|{main}")])
}

// Volume follows whichever speaker is in use, so its pin does too.
fn pin_key(key: &str) -> &str {
    ["volume|", "mute|", "mic_volume|", "mic_mute|"].into_iter().find(|k| key.starts_with(k)).unwrap_or(key)
}

fn can_pin(key: &str) -> bool {
    !key.is_empty() && key != FOLDER && !key.starts_with(DO) && !key.starts_with(FILE)
}

fn pinned(k: &mut Kept, p: &Picture, key: &str) -> Option<Line> {
    if key == DARK {
        let v = p.values.iter().find(|v| v.id == "app_dark")?;
        return Some(Line { key: DARK.into(), name: tr("Dark mode"), note: tr("Apps and the taskbar"), ..line(k, v, "", p.beat) });
    }
    if let Some(id) = key.strip_prefix(GO) {
        let at = PAGES.iter().find(|p| p.id == id)?;
        return Some(page_line(at, if at.up.is_empty() { "" } else { page(at.up).name }));
    }
    if let Some(v) = p.values.iter().find(|v| pin_key(&v.key) == key) {
        return Some(if is_list(v.id) { spot_line(k, v, v.name, p.beat) } else { line(k, v, &v.place, p.beat) });
    }
    PAGES.iter().flat_map(|at| at.parts.iter().flat_map(|x| x.rows).map(move |r| (at, r))).find_map(|(at, r)| match r {
        Row::Run(name, _, icon, file, _) if key.strip_prefix(RUN) == Some(*file) => Some(run_line(name, at.name, icon, file)),
        Row::Win(name, _, icon, link, _) if key == *link => Some(open_line(name, at.name, icon, link)),
        _ => None,
    })
}

// The list with this one added at the end, or taken out.
pub fn pin(key: &str, on: bool) -> Option<Vec<String>> {
    with(|k| {
        let p = k.picture.as_ref()?;
        let (key, mut all) = (pin_key(key), pins(p));
        let had = all.iter().position(|x| x == key);
        match (on, had) {
            (true, None) if can_pin(key) => all.push(key.into()),
            (false, Some(i)) => drop(all.remove(i)),
            _ => return None,
        }
        Some(all)
    })
}

fn mark(p: &Picture, mut lines: Vec<Line>) -> Vec<Line> {
    let all = pins(p);
    for l in &mut lines {
        l.pin = if !can_pin(&l.key) { 0 } else if all.iter().any(|x| pin_key(&l.key) == x) { 2 } else { 1 };
    }
    lines
}

fn is_admin(key: &str) -> bool {
    settings::split(key).is_some_and(|(k, _)| k.admin)
}

fn different(k: &Kept, p: &Picture) -> Vec<Line> {
    let Some(file) = &k.file else { return vec![] };
    let all = carry::different(&p.values, file);
    let mut out = vec![];
    let quick = all.iter().filter(|d| !is_admin(&d.0.key)).count();
    if quick > 1 {
        let note = if quick < all.len() { "The ones that need admin stay in the list, to pick one by one" } else { "" };
        out.push(button(USE_ALL.into(), "Use them all", note, "check", "Use"));
    }
    if all.is_empty() {
        out.push(info("This PC already matches the file", "", "check"));
    }
    for (v, theirs) in all {
        let theirs = settings::split(&v.key).map_or(theirs.into(), |(k, _)| (k.show)(theirs));
        let gap = if v.id == "access" { " " } else { " \u{b7} " };
        let name = if v.place.is_empty() { tr(v.name) } else { format!("{}{gap}{}", tr(v.name), tr(&v.place)).into() };
        out.push(Line { name, ..button(format!("{FILE}{}", v.key), "", &format!("{} now, {theirs} in the file", v.text), icon(v.id), "Use") });
    }
    if carry::leaves_out(&p.values, file) {
        out.push(info("Some settings in the file don't fit this PC", "", "about"));
    }
    out
}

pub fn file_text() -> String {
    with(|k| k.picture.as_ref().map(|p| carry::write(&p.values))).unwrap_or_default()
}

pub fn compare(ui: &App, file: carry::File) {
    with(|k| k.file = Some(file));
    show(ui);
}

// What a press on one of the differences should set.
pub fn from_file(key: &str) -> Vec<(String, String)> {
    with(|k| {
        let (Some(p), Some(file)) = (&k.picture, &k.file) else { return vec![] };
        let all = carry::different(&p.values, file);
        let picked = |v: &Shown| if key == USE_ALL { !is_admin(&v.key) } else { key.strip_prefix(FILE) == Some(v.key.as_str()) };
        all.into_iter().filter(|d| picked(d.0)).map(|(v, x)| (v.key.clone(), x.to_string())).collect()
    })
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
                    "carry" => "Save your settings, load them on another PC",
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
            Row::File => out.extend([
                button(SAVE.into(), "Save your settings", "Most of what you can change here. No names, passwords or apps", "file", "Save"),
                button(LOAD.into(), "Load a file", "You see what's different first. Nothing changes until you pick it", "search", "Choose"),
            ]),
            Row::Different => out.extend(different(k, p)),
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
    if out.is_empty() && !matches!(rows.first(), Some(Row::Different)) {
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
        update(&k.groups[i], mark(p, lines));
    }
    let screen = p.screens.get(k.monitor).filter(|_| now.id == "display");
    let up = page(now.up);
    let view = View {
        id: now.id.into(),
        up: if now.up.is_empty() { "" } else { up.id }.into(),
        up_name: tr(if now.up.is_empty() { "" } else { up.name }),
        side: if now.up.is_empty() { now.id } else { up.id }.into(),
        icon: now.icon.into(),
        name: tr(now.name),
        lead: tr(screen.map_or(now.name, |s| s.name.as_str())),
        rest: tr(&screen.map_or(now.rest.into(), |s| format!("runs at {}\u{a0}×\u{a0}{}, {}\u{a0}Hz.", s.w, s.h, s.hz))),
        link: now.link.into(),
    };
    if fresh {
        let parts = now.parts.iter().zip(&k.groups);
        let groups: Vec<Group> = parts.map(|(x, m)| Group { icon: x.icon.into(), title: tr(x.title), note: tr(x.note), lines: m.clone().into() }).collect();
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
            name: tr(&s.name),
            note: if s.main { tr("Main screen") } else { format!("{} × {}", s.w, s.h).into() },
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
        title: tr(&title),
        note: tr(&note),
        yes: tr(yes),
        no: tr(no),
        seconds,
        ..Default::default()
    };
    match ask {
        None => Question { seconds: -1, ..Default::default() },
        Some(Ask::Keep { name, text }) => make("Keep this?".into(), format!("{name} is now {text}. If you do nothing, it goes back by itself."), "Keep it", "Put it back", 15),
        Some(Ask::Again { name, now, old }) => {
            make("It's changed again since.".into(), format!("{name} is now {now}. Do you still want to put back {old}?"), "Put it back", "Leave it", -1)
        }
        Some(Ask::All(_)) => make(
            "Undo all of these?".into(),
            "Each setting goes back to what it was. The ones about your screens, or that need admin, stay for you to undo one by one.".into(),
            "Undo",
            "Cancel",
            -1,
        ),
        Some(Ask::Clear) => make("Clear the history?".into(), "Your settings stay as they are, but you can't undo old changes after this.".into(), "Clear it", "Keep it", -1),
    }
}

fn days(k: &Kept, p: &Picture, today: DateTime<Local>) -> (Vec<Day>, usize) {
    let shown = AT_ONCE * (k.more + 1);
    let mut out: Vec<(String, Vec<Change>)> = vec![];
    let fits = |e: &&Entry| (k.only == 0 || (k.only == 1) == (e.by == By::Rivoli)) && k.one.as_ref().is_none_or(|o| *o == e.key);
    let all = p.entries.iter().filter(fits).count();
    for e in p.entries.iter().rev().filter(fits).take(shown) {
        let title = day_name(local(e.at), today);
        if out.last().is_none_or(|d| d.0 != title) {
            out.push((title, vec![]));
        }
        if let Some(d) = out.last_mut() {
            d.1.push(change(e, &p.values));
        }
    }
    let now = |key: &str| p.values.iter().find(|v| v.key == key).map(|v| v.value.as_str());
    let several = |items: &[Change]| {
        let ids: Vec<i32> = items.iter().map(|c| c.id).collect();
        ids.len() > 1 && !work::all_back(&p.entries, &ids, now).is_empty()
    };
    let days = out
        .into_iter()
        .map(|(title, items)| Day {
            title: title.into(),
            several: several(&items),
            note: tr(&if words::english() { count(items.len(), "change", "changes").to_lowercase() } else { format!("{} changes", items.len()) }),
            items: ModelRc::new(VecModel::from(items)),
        })
        .collect();
    (days, all.saturating_sub(shown))
}

pub fn show(ui: &App) {
    let data = Data::get(ui);
    with(|k| {
        let Some(p) = k.picture.take() else { return };
        k.monitor = k.monitor.min(p.screens.len().saturating_sub(1));

        let lines = home(k, &p);
        update(&k.home, mark(&p, lines));
        fill(k, &p, &data);
        let lines = find(k, &p, &k.query.clone(), FOUND, false);
        update(&k.found, mark(&p, lines));

        if k.one.as_ref().is_some_and(|o| !p.entries.iter().any(|e| e.key == *o)) {
            k.one = None;
        }

        let today = Local::now();
        let of_today: Vec<&Entry> = p.entries.iter().rev().filter(|e| local(e.at).date_naive() == today.date_naive()).collect();
        let all = of_today.len();
        let mut told = HashSet::new();
        let of_today: Vec<&Entry> = of_today.into_iter().filter(|e| told.insert(&e.key)).collect();
        let n = of_today.len();
        update(&k.today, of_today.iter().take(ON_HOME).map(|e| change(e, &p.values)).collect());
        data.set_today_more(all.saturating_sub(n.min(ON_HOME)) as i32);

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
                e if words::english() => format!("{} of them outside Rivoli.", count(e, "", "").trim().to_lowercase()),
                e => format!("{e} of them outside Rivoli."),
            };
            let rest = if n == 1 && elsewhere == 0 { "by you, right here.".to_string() } else { rest };
            (if words::english() { format!("{} changed today,", count(n, "setting", "settings")) } else { format!("{n} settings changed today,") }, rest)
        };
        data.set_lead(tr(&lead));
        data.set_rest(tr(&rest));

        let (list, older) = days(k, &p, today);
        let same = data.get_days().row_count() == list.len()
            && data.get_days().iter().zip(&list).all(|(a, b)| a.title == b.title && a.note == b.note && a.several == b.several && a.items.iter().eq(b.items.iter()));
        if !same {
            data.set_days(ModelRc::new(VecModel::from(list)));
        }
        data.set_older(older as i32);
        data.set_only(k.only);
        let one = k.one.as_ref().and_then(|o| p.entries.iter().rev().find(|e| e.key == *o));
        data.set_one(one.map(|e| tr(&e.name)).unwrap_or_default());
        data.set_any(!p.entries.is_empty());
        // Counts what the list below shows, unless that is nothing.
        let listed = data.get_days().iter().map(|d| d.items.row_count()).sum::<usize>() + older;
        let (lead, rest) = match if listed > 0 { listed } else { p.entries.len() } {
            0 => ("No changes yet,".into(), "they'll be listed here by day."),
            n if words::english() => (format!("{} so far,", count(n, "change", "changes")), "each with what it was before."),
            n => (format!("{n} changes so far,"), "each with what it was before."),
        };
        data.set_days_lead(tr(&lead));
        data.set_days_rest(tr(rest));

        let monitors = map(&p);
        if !data.get_monitors().iter().eq(monitors.iter().cloned()) {
            data.set_monitors(ModelRc::new(VecModel::from(monitors)));
        }
        data.set_monitor(k.monitor as i32);

        data.set_keeping(p.prefs.on);
        data.set_news_auto(!p.prefs.by_hand);
        data.set_levels(p.prefs.levels);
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
    speak(ui, prefs.language);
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
    with(|k| {
        k.page = Some(page(id));
        k.one = None;
    });
    show(ui);
}

// Remembers the page being left, unless it is the same one again.
pub fn leave(to: &str) {
    with(|k| {
        let here = k.page.map_or(PAGES[0].id, |p| p.id);
        if here != to {
            k.trail.push(here);
            k.ahead.clear();
        }
    });
}

pub fn step(forward: bool) -> Option<&'static str> {
    with(|k| {
        let here = k.page.map_or(PAGES[0].id, |p| p.id);
        let (from, to) = if forward { (&mut k.ahead, &mut k.trail) } else { (&mut k.trail, &mut k.ahead) };
        let next = from.pop()?;
        to.push(here);
        Some(next)
    })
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
    data.set_notice(tr(text));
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
    };
    data.set_question(Question { open: true, title: tr(&title), note: tr(note), yes: tr(yes), no: tr("Cancel"), seconds: -1, secret, hide, hint: tr(hint) });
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
            let lines = find(k, &p, &k.query.clone(), FOUND, false);
            update(&k.found, mark(&p, lines));
            k.picture = Some(p);
        }
    });
}

pub fn only(ui: &App, which: i32) {
    with(|k| (k.only, k.more) = (which, 0));
    show(ui);
}

// Every change of the setting this one belongs to, or of all settings again.
pub fn only_one(ui: &App, id: i32) {
    with(|k| {
        let entries = k.picture.as_ref().map(|p| p.entries.as_slice()).unwrap_or_default();
        k.one = entries.iter().find(|e| e.id == id).map(|e| e.key.clone());
        (k.only, k.more) = (0, 0);
    });
    show(ui);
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
        data.set_quick(k.quick.clone().into());
        data.set_today(k.today.clone().into());
    });
    data.set_question(question(&None));
    Words::get(ui).on_t(|s, _| tr(&s));
    speak(ui, 0);
    wear(ui, 0, 0, None);
    let tints = COLOURS.iter().map(|c| u32::from_str_radix(c.0, 16).unwrap_or(0) | 0xff00_0000);
    data.set_tints(ModelRc::new(VecModel::from_iter(tints.map(slint::Color::from_argb_encoded))));
    Theme::get(ui).on_words(|s, _| ModelRc::new(VecModel::from(words::pieces(&s))));
}

pub fn speak(ui: &App, language: u8) {
    if !words::choose(ui, language) {
        return;
    }
    let data = Data::get(ui);
    let sides = PAGES.iter().filter(|p| p.up.is_empty()).map(|p| Side { id: p.id.into(), icon: p.icon.into(), name: tr(p.name) });
    data.set_sides(ModelRc::new(VecModel::from_iter(sides)));
    data.set_tint_names(ModelRc::new(VecModel::from_iter(COLOURS.iter().map(|c| tr(c.1)))));
    about_rivoli(&data);
    with(|k| {
        k.near = Near::open(words::tag());
        k.about.clear();
        k.credits.clear();
        k.worn = None;
    });
    data.set_view(View::default());
    show(ui);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_words_find_things() {
        let near = Near::open("en");
        let all = shown();
        let (texts, hits) = index(all.iter(), &near);
        let found = |q: &str| seek::rank(q, &near, &texts).into_iter().map(|h| called(&hits[h.1])).collect::<Vec<_>>();
        assert_eq!(found("hz")[0], "Refresh rate");
        assert!(found("mic")[0].starts_with("Microphone"));
        assert!(found("dark")[0].starts_with("Dark mode"));
        assert_eq!(found("mouse accel")[0], "Enhance pointer precision");
        assert_eq!(found("wi-fi")[0], "Wi-Fi");
        assert_eq!(found("sound")[0], "Sound");
        assert_eq!(found("screen")[0], "Display");
        assert!(found("zzz").is_empty() && found("  ").is_empty() && found("-").is_empty());
        for (q, want) in [
            ("screen too yellow", "Night light"),
            ("my screen is orange", "Night light"),
            ("loud", "Volume"),
            ("too loud", "Volume"),
            ("brigthness", "Brightness"),
            ("volme", "Volume"),
            ("blutooth", "Bluetooth"),
            ("game stutter", "Variable refresh rate"),
            ("everything is too small", "Scaling"),
            ("mouse too slow", "Pointer speed"),
            ("airpods", "Bluetooth"),
            ("annoying popups", "Notifications"),
            ("forgot password", "Sign-in options"),
            ("battery drains", "Power mode"),
            ("wrong time", "Set the time by itself"),
            ("pc slow at boot", "Startup"),
            ("black screen turns off", "Turn the screen off after"),
        ] {
            let all = found(q);
            assert!(all.iter().take(5).any(|n| *n == want), "{q} finds {:?}", &all[..all.len().min(8)]);
        }
    }

    fn shown() -> Vec<Shown> {
        let of = |k: &settings::Kind| Shown {
            key: format!("{}|", k.id),
            id: k.id,
            name: k.name,
            text: String::new(),
            control: Control::Open,
            words: k.words,
            link: k.link,
            level: k.level,
            place: String::new(),
            value: String::new(),
        };
        settings::kinds().map(of).filter(|v| !is_list(v.id)).collect()
    }

    fn called(h: &Hit) -> &'static str {
        match h {
            Hit::Value(v) => v.name,
            Hit::Page(p) => p.name,
            Hit::Row(_, Row::Win(n, ..) | Row::Run(n, ..)) => n,
            Hit::Row(..) => "",
        }
    }

    #[test]
    fn goes_back_the_way_it_came() {
        let turn = |id: &str| with(|k| k.page = Some(page(id)));
        for id in ["system", "display", "display", "mouse"] {
            leave(id);
            turn(id);
        }
        let mut seen = vec![];
        for forward in [false, false, true, false, false, false] {
            let to = step(forward);
            to.into_iter().for_each(turn);
            seen.push(to.unwrap_or("-"));
        }
        assert_eq!(seen, ["display", "system", "display", "system", "home", "-"]);
        leave("sound");
        assert_eq!(step(true), None);
    }

    #[test]
    fn own_words_find_things() {
        let missed = RefCell::new(vec![]);
        for (tag, asked) in [
            ("de", ["helligkeit", "auflösung", "maus", "bildschirm zu gelb", "zu laut", "helligkiet"]),
            ("fr", ["luminosite", "resolution", "souris", "écran trop jaune", "trop fort", "luminosté"]),
            ("es", ["brillo", "resolucion", "raton", "pantalla muy amarilla", "muy alto", "brilo"]),
            ("it", ["luminosità", "risoluzione", "mouse", "schermo troppo giallo", "troppo forte", "luminosta"]),
            ("pt-BR", ["brilho", "resolução", "mouse", "tela muito amarela", "muito alto", "brilo"]),
            ("nl", ["helderheid", "resolutie", "muis", "scherm te geel", "te hard", "helderhied"]),
            ("pl", ["jasność", "rozdzielczość", "mysz", "ekran za żółty", "za głośno", "jasnośc"]),
            ("tr", ["parlaklik", "cozunurluk", "fare", "ekran çok sarı", "çok yüksek", "parlklik"]),
            ("ru", ["яркость", "разреш", "мышь", "экран слишком желтый", "слишком громко", "яркотсь"]),
            ("uk", ["яскравість", "роздільна", "миша", "екран занадто жовтий", "занадто гучно", "яскравсіть"]),
            ("ja", ["明るさ", "解像", "マウス", "画面が黄色い", "音がうるさい", "明るさ"]),
            ("ko", ["밝기", "해상", "마우스", "화면이 너무 노란색", "너무 시끄러워", "밝기"]),
            ("zh-Hans", ["亮度", "分辨", "鼠标", "屏幕太黄", "太吵了", "亮度"]),
            ("ar", ["سطوع", "الدقة", "الفأرة", "الشاشة صفراء جدا", "الصوت عالي", "السطوغ"]),
            ("he", ["בהירות", "רזולוציה", "עכבר", "המסך צהוב מדי", "רועש מדי", "בהירוט"]),
        ] {
            words::speak(tag);
            let near = Near::open(tag);
            let all = shown();
            let (texts, hits) = index(all.iter(), &near);
            let finds = |q: &str, want: &str| {
                let all: Vec<&str> = seek::rank(q, &near, &texts).into_iter().take(FOUND).map(|h| called(&hits[h.1])).collect();
                if !all.contains(&want) {
                    missed.borrow_mut().push(format!("{tag}: {q} finds {all:?}, not {want}"));
                }
            };
            for (q, want) in asked.into_iter().zip(["Brightness", "Resolution", "Mouse", "Night light", "Volume", "Brightness"]) {
                finds(q, want);
            }
            finds("mouse", "Mouse");
        }
        words::speak("en");
        assert!(missed.borrow().is_empty(), "{:#?}", missed.borrow());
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
                    Row::Things(_) | Row::File | Row::Different => {}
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
