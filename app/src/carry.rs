use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use settings::Control;

use crate::work::Shown;

pub const NAME: &str = "Rivoli settings.json";

pub type File = BTreeMap<String, String>;

#[derive(Serialize, Deserialize)]
struct Saved {
    rivoli_settings: u32,
    settings: File,
}

// These belong to this one PC, or to this one moment.
const STAYS: [&str; 15] = [
    "airplane",
    "bluetooth",
    "dnd",
    "hotspot",
    "lock_picture",
    "main_screen",
    "microphone",
    "night",
    "pause_updates",
    "printer",
    "proxy",
    "remote_desktop",
    "speaker",
    "voice",
    "wifi",
];
const WITH_PARTS: [&str; 3] = ["access", "screen_timeout", "sleep_after"];

fn travels(v: &Shown) -> bool {
    let part = v.key.split_once('|').map_or("", |k| k.1);
    let asks = settings::split(&v.key).is_none_or(|(k, _)| k.ask);
    !asks && !v.level && !STAYS.contains(&v.id) && (part.is_empty() || WITH_PARTS.contains(&v.id)) && !matches!(v.control, Control::Picture | Control::Open)
}

fn fits(v: &Shown, value: &str) -> bool {
    match &v.control {
        Control::Switch { other, .. } => value == v.value || value == other,
        Control::Slide { low, high, .. } => value.parse::<f32>().is_ok_and(|n| (*low..=*high).contains(&n)),
        Control::Pick(all) => all.iter().any(|o| o.0 == value),
        Control::Tint => value.len() == 6 && value.bytes().all(|b| b.is_ascii_hexdigit()),
        _ => false,
    }
}

pub fn write(values: &[Shown]) -> String {
    let settings = values.iter().filter(|v| travels(v)).map(|v| (v.key.clone(), v.value.clone())).collect();
    serde_json::to_string_pretty(&Saved { rivoli_settings: 1, settings }).unwrap_or_default()
}

pub fn read(bytes: &[u8]) -> Option<File> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let saved: Saved = serde_json::from_slice(bytes).ok()?;
    (saved.rivoli_settings == 1).then_some(saved.settings)
}

pub fn open(path: &std::path::Path) -> Option<File> {
    if std::fs::metadata(path).ok()?.len() > 1 << 20 {
        return None;
    }
    read(&std::fs::read(path).ok()?)
}

pub fn different<'a>(values: &'a [Shown], file: &'a File) -> Vec<(&'a Shown, &'a str)> {
    let theirs = |v: &'a Shown| file.get(&v.key).map(|x| (v, x.as_str()));
    values.iter().filter(|v| travels(v)).filter_map(theirs).filter(|(v, x)| *x != v.value && fits(v, x)).collect()
}

// Whether the file has something this PC can't take.
pub fn leaves_out(values: &[Shown], file: &File) -> bool {
    file.iter().any(|(key, x)| !values.iter().any(|v| v.key == *key && travels(v) && (*x == v.value || fits(v, x))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(id: &'static str, part: &str, value: &str, control: Control) -> Shown {
        Shown { id, key: format!("{id}|{part}"), name: id, place: String::new(), value: value.into(), text: value.into(), words: "", link: "", level: false, control }
    }

    fn some() -> Vec<Shown> {
        let switch = |on: bool| Control::Switch { on, other: if on { "off" } else { "on" }.into() };
        vec![
            value("app_dark", "", "on", switch(true)),
            value("wifi", "", "on", switch(true)),
            value("access", "webcam", "off", switch(false)),
            value("startup", "run:Some app", "on", switch(true)),
            value("scroll_lines", "", "3", Control::Slide { at: 3., low: 1., high: 20. }),
            value("taskbar_align", "", "1", Control::Pick(vec![("0".into(), "Left".into()), ("1".into(), "Center".into())])),
            value("accent", "", "0078d4", Control::Tint),
        ]
    }

    #[test]
    fn comes_back_as_it_was() {
        let text = write(&some());
        let file = read(text.as_bytes()).unwrap();
        assert_eq!(file.len(), 5, "{text}");
        assert!(!text.contains("Some app") && !text.contains("wifi"));
        assert!(different(&some(), &file).is_empty() && !leaves_out(&some(), &file));
    }

    #[test]
    fn takes_only_what_fits() {
        let mut file = read(write(&some()).as_bytes()).unwrap();
        for (key, x) in [("app_dark|", "off"), ("scroll_lines|", "900"), ("taskbar_align|", "7"), ("accent|", "red"), ("wifi|", "off"), ("startup|run:Some app", "off"), ("nothing|", "1")] {
            file.insert(key.into(), x.into());
        }
        let all = some();
        let found: Vec<_> = different(&all, &file).iter().map(|d| (d.0.id, d.1)).collect();
        assert_eq!(found, [("app_dark", "off")]);
        assert!(leaves_out(&all, &file));
    }

    #[test]
    fn opens_what_it_saved() {
        let path = std::env::temp_dir().join(format!("rivoli-carry-{}.json", std::process::id()));
        std::fs::write(&path, write(&some())).unwrap();
        let file = open(&path);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(file.map(|f| f.len()), Some(5));
        assert!(open(&path).is_none());
    }

    #[test]
    fn refuses_other_files() {
        for text in ["", "{}", "[1]", r#"{"settings":{}}"#, r#"{"rivoli_settings":2,"settings":{}}"#, r#"{"rivoli_settings":1,"settings":{"a|":1}}"#] {
            assert!(read(text.as_bytes()).is_none(), "{text}");
        }
    }
}
