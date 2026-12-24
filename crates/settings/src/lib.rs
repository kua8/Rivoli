mod home;
pub mod about;
pub mod accent;
pub mod admin;
mod apps;
mod audio;
pub mod display;
mod extra;
pub mod faces;
mod gear;
mod input;
mod last;
mod look;
mod more;
mod night;
mod power;
mod radio;
mod region;
mod rest;
mod simple;
mod states;
pub mod themes;
pub mod things;
mod watch;
mod win;

pub use home::{home, portable};
pub use win::{is_raw, plain};

pub use apps::choose_app;
pub use extra::choose_font;
pub use region::{choose, choose_picture, choose_where};
pub use states::states;
pub use watch::watch;
pub use win::R;

use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

pub struct Spot {
    pub part: String,
    pub place: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Control {
    Switch { on: bool, other: String },
    Slide { at: f32, low: f32, high: f32 },
    Pick(Vec<(String, String)>),
    Picture,
    Tint,
    Open,
}

pub struct Kind {
    pub id: &'static str,
    pub name: &'static str,
    pub words: &'static str,
    pub link: &'static str,
    pub ask: bool,
    pub level: bool,
    pub slow: bool,
    pub admin: bool,
    pub read: fn() -> R<Vec<Spot>>,
    pub write: fn(&str, &str) -> R<()>,
    pub show: fn(&str) -> String,
    pub control: fn(&str, &str) -> Control,
}

#[derive(Clone)]
pub struct Value {
    pub kind: &'static Kind,
    pub key: String,
    pub place: String,
    pub value: String,
}

macro_rules! kind {
    ($id:literal, $name:literal, $words:literal, $link:expr, $read:expr, $write:expr, $show:expr, $control:expr) => {
        Kind { id: $id, name: $name, words: $words, link: $link, ask: false, level: false, slow: false, admin: false, read: $read, write: $write, show: $show, control: $control }
    };
}
use kind;

const fn slow(k: Kind) -> Kind {
    Kind { slow: true, ..k }
}

static KINDS: [&[Kind]; 16] = [
    &display::KINDS,
    &audio::KINDS,
    &radio::KINDS,
    &input::KINDS,
    &look::KINDS,
    &power::KINDS,
    accent::KINDS,
    region::KINDS,
    simple::KINDS,
    apps::KINDS,
    more::KINDS,
    admin::KINDS,
    rest::KINDS,
    gear::KINDS,
    last::KINDS,
    night::KINDS,
];

pub fn kinds() -> impl Iterator<Item = &'static Kind> {
    KINDS.iter().flat_map(|k| k.iter())
}

pub fn split(key: &str) -> Option<(&'static Kind, &str)> {
    let (id, part) = key.split_once('|')?;
    Some((kinds().find(|k| k.id == id)?, part))
}

pub fn start_thread() {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

pub fn read(kind: &'static Kind) -> R<Vec<Value>> {
    let spots = (kind.read)()?;
    Ok(spots.into_iter().map(|s| Value { kind, key: format!("{}|{}", kind.id, s.part), place: s.place, value: s.value }).collect())
}

pub fn read_one(key: &str) -> R<String> {
    let (kind, _) = split(key).ok_or("unknown setting")?;
    let all = read(kind)?;
    all.into_iter().find(|v| v.key == key).map(|v| v.value).ok_or_else(|| "It isn't connected right now.".into())
}

pub fn write(key: &str, value: &str) -> R<()> {
    let (kind, part) = split(key).ok_or("unknown setting")?;
    (kind.write)(part, value)
}

fn one(value: String) -> R<Vec<Spot>> {
    Ok(vec![Spot { part: String::new(), place: String::new(), value }])
}

fn percent(v: &str) -> String {
    format!("{v}%")
}

fn on_off_text(v: &str) -> String {
    if v == "on" { "On" } else { "Off" }.into()
}

fn switch(_: &str, v: &str) -> Control {
    Control::Switch { on: v == "on", other: win::on_off(v != "on") }
}

fn slide<const LOW: u32, const HIGH: u32>(_: &str, v: &str) -> Control {
    let (low, high) = (LOW as f32, HIGH as f32);
    Control::Slide { at: v.parse().unwrap_or(high).clamp(low, high), low, high }
}
