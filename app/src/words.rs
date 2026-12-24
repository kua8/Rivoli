use std::cell::RefCell;
use std::collections::HashMap;

use slint::{Global, Model, ModelRc, SharedString, VecModel};
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::Globalization::{GetDateFormatEx, NormalizationD, NormalizeString, DATE_MONTHDAY, ENUM_DATE_FORMATS_FLAGS};

use crate::{lines, App, Data, Words};

pub struct Language {
    // This number is what gets saved, so it never changes.
    id: u8,
    tag: &'static str,
    name: &'static str,
    list: &'static str,
}

const fn language(id: u8, tag: &'static str, name: &'static str, list: &'static str) -> Language {
    Language { id, tag, name, list }
}

const ENGLISH: usize = 0;
const LANGUAGES: &[Language] = &[
    language(1, "en", "English", "{}"),
    language(2, "de", "Deutsch", include_str!("../lang/de.json")),
    language(3, "fr", "Français", include_str!("../lang/fr.json")),
    language(4, "es", "Español", include_str!("../lang/es.json")),
    language(5, "it", "Italiano", include_str!("../lang/it.json")),
    language(6, "pt-BR", "Português (Brasil)", include_str!("../lang/pt-BR.json")),
    language(7, "ru", "Русский", include_str!("../lang/ru.json")),
    language(8, "pl", "Polski", include_str!("../lang/pl.json")),
    language(9, "tr", "Türkçe", include_str!("../lang/tr.json")),
    language(10, "nl", "Nederlands", include_str!("../lang/nl.json")),
    language(11, "uk", "Українська", include_str!("../lang/uk.json")),
    language(12, "ja", "日本語", include_str!("../lang/ja.json")),
    language(13, "ko", "한국어", include_str!("../lang/ko.json")),
    language(14, "zh-Hans", "简体中文", include_str!("../lang/zh-Hans.json")),
    language(15, "ar", "العربية", include_str!("../lang/ar.json")),
    language(16, "he", "עברית", include_str!("../lang/he.json")),
];

struct Sentence {
    english: Vec<&'static str>,
    own: String,
}

struct Book {
    at: usize,
    exact: HashMap<String, String>,
    sentences: Vec<Sentence>,
    seen: HashMap<String, SharedString>,
}

thread_local!(static BOOK: RefCell<Book> = RefCell::new(open(ENGLISH)));

fn open(at: usize) -> Book {
    let exact: HashMap<String, String> = serde_json::from_str(LANGUAGES[at].list).unwrap_or_default();
    let mut sentences: Vec<Sentence> =
        exact.iter().filter(|(k, _)| k.contains("{}")).map(|(k, own)| Sentence { english: String::leak(k.clone()).split("{}").collect(), own: own.clone() }).collect();
    // The one that says the most wins.
    sentences.sort_by_key(|s| (std::cmp::Reverse(s.english.iter().map(|p| p.len()).sum::<usize>()), s.english.concat()));
    Book { at, exact, sentences, seen: HashMap::new() }
}

fn parts<'a>(english: &[&str], text: &'a str) -> Option<Vec<&'a str>> {
    let (first, rest) = english.split_first()?;
    let (last, middle) = rest.split_last()?;
    let mut left = text.strip_prefix(first)?;
    let mut out = vec![];
    for m in middle {
        let (a, b) = left.split_once(m)?;
        out.push(a);
        left = b;
    }
    out.push(left.strip_suffix(last)?);
    out.iter().all(|p| !p.is_empty()).then_some(out)
}

fn form(tag: &str, n: u64) -> usize {
    let (ten, hundred) = (n % 10, n % 100);
    let few = (2..=4).contains(&ten) && !(12..=14).contains(&hundred);
    match tag {
        "ru" | "uk" => match () {
            _ if ten == 1 && hundred != 11 => 0,
            _ if few => 1,
            _ => 2,
        },
        "pl" => match () {
            _ if n == 1 => 0,
            _ if few => 1,
            _ => 2,
        },
        "cs" => match n {
            1 => 0,
            2..=4 => 1,
            _ => 2,
        },
        "ar" => match () {
            _ if n == 1 => 0,
            _ if n == 2 => 1,
            _ if (3..=10).contains(&hundred) => 2,
            _ => 3,
        },
        "fr" | "pt-BR" => (n > 1) as usize,
        _ => (n != 1) as usize,
    }
}

fn fill(own: &str, tag: &str, with: &[String]) -> String {
    let forms: Vec<&str> = own.split('|').collect();
    let number = with.iter().find_map(|w| w.parse().ok()).unwrap_or(2);
    let own = forms[form(tag, number).min(forms.len() - 1)];
    let mut out = String::new();
    let (mut rest, mut next) = (own, 0);
    while let Some((a, b)) = rest.split_once('{') {
        let Some((which, b)) = b.split_once('}') else { break };
        let i = which.parse::<usize>().map_or(next, |n| n - 1);
        next += 1;
        out += a;
        out += with.get(i).map_or("", |w| w);
        rest = b;
    }
    out + rest
}

impl Book {
    fn say(&self, text: &str, deep: u8) -> Option<String> {
        if let Some(own) = self.exact.get(text) {
            return Some(own.clone());
        }
        if deep == 0 {
            return None;
        }
        let flips = lines::flips(LANGUAGES[self.at].tag);
        self.sentences.iter().find_map(|s| {
            let found = parts(&s.english, text)?;
            let with: Vec<String> = found.into_iter().map(|p| self.say(p, deep - 1).unwrap_or_else(|| if flips { lines::kept(p) } else { p.into() })).collect();
            Some(fill(&s.own, LANGUAGES[self.at].tag, &with))
        })
    }
}

// Everything inside Rivoli and its history stays in English. This turns it into what gets shown.
pub fn tr(text: &str) -> SharedString {
    BOOK.with_borrow_mut(|b| {
        if b.at == ENGLISH || text.is_empty() {
            return text.into();
        }
        if let Some(s) = b.seen.get(text) {
            return s.clone();
        }
        let own = b.say(text, 3);
        #[cfg(test)]
        if own.is_none() {
            MISSING.with_borrow_mut(|m| m.insert(text.into()));
        }
        let flips = lines::flips(LANGUAGES[b.at].tag);
        let own: SharedString = own.map_or(text.into(), |o| if flips { lines::marked(o).into() } else { o.into() });
        if b.seen.len() > 5000 {
            b.seen.clear();
        }
        b.seen.insert(text.into(), own.clone());
        own
    })
}

// The other words someone may search for.
pub fn search_words(words: &str) -> String {
    BOOK.with_borrow(|b| {
        words.split_whitespace().filter_map(|w| b.exact.get(&format!("search:{}", if w == "colour" { "color" } else { w }))).cloned().collect::<Vec<_>>().join(" ")
    })
}

// Small letters without accents, so "resolucion" finds "Resolución".
pub fn plain(text: &str) -> String {
    let low = lines::bare(text).to_lowercase().replace('ı', "i").replace('ł', "l").replace('ß', "ss");
    if low.is_ascii() {
        return low;
    }
    let from = windows::core::HSTRING::from(low.as_str());
    let mut out = vec![0u16; from.len() * 4 + 16];
    let n = unsafe { NormalizeString(NormalizationD, &from, Some(&mut out)) };
    if n <= 0 {
        return low;
    }
    String::from_utf16_lossy(&out[..n as usize]).chars().filter(|c| !matches!(c, '\u{300}'..='\u{36f}' | '\u{591}'..='\u{5c7}' | '\u{64b}'..='\u{655}' | '\u{640}')).collect()
}

#[cfg(test)]
pub fn speak(tag: &str) {
    BOOK.set(open(LANGUAGES.iter().position(|l| l.tag == tag).unwrap()));
}

#[cfg(test)]
thread_local!(pub static MISSING: RefCell<std::collections::BTreeSet<String>> = RefCell::default());

pub fn english() -> bool {
    BOOK.with_borrow(|b| b.at == ENGLISH)
}

pub fn tag() -> &'static str {
    LANGUAGES[BOOK.with_borrow(|b| b.at)].tag
}

pub fn pieces(text: &str) -> Vec<SharedString> {
    lines::pieces(text, tag())
}

pub fn day(year: u16, month: u16, day: u16, with_year: bool) -> Option<String> {
    let tag = tag();
    let t = SYSTEMTIME { wYear: year, wMonth: month, wDay: day, ..Default::default() };
    let ask = |flags: ENUM_DATE_FORMATS_FLAGS, how: Option<&str>| {
        let how = how.map(windows::core::HSTRING::from);
        let mut out = [0u16; 128];
        let how = how.as_ref().map_or(windows::core::PCWSTR::null(), |h| windows::core::PCWSTR(h.as_ptr()));
        let n = unsafe { GetDateFormatEx(&windows::core::HSTRING::from(tag), flags, Some(&t), how, Some(&mut out), None) };
        (n > 1).then(|| String::from_utf16_lossy(&out[..n as usize - 1]))
    };
    let date = ask(DATE_MONTHDAY, None)?;
    Some(if with_year { format!("{date} {year}") } else { format!("{}, {date}", ask(Default::default(), Some("dddd"))?) })
}

fn best(tag: &str) -> usize {
    lines::best(tag, LANGUAGES.iter().map(|l| l.tag))
}

// Nothing saved means the language Windows uses.
pub fn choose(ui: &App, id: u8) -> bool {
    let at = LANGUAGES.iter().position(|l| l.id == id).unwrap_or_else(|| best(&lines::of_windows()));
    let data = Data::get(ui);
    data.set_language(LANGUAGES.iter().position(|l| l.id == id).map_or(0, |i| i as i32 + 1));
    let same = BOOK.with_borrow(|b| b.at == at);
    if !same {
        BOOK.set(open(at));
    }
    if same && data.get_languages().row_count() > 0 {
        return false;
    }
    let words = Words::get(ui);
    let l = &LANGUAGES[at];
    let font = lines::font(l.tag);
    words.set_text_font(if font.is_empty() { "PM Text" } else { font }.into());
    words.set_head_font(if font.is_empty() { "PM Display" } else { font }.into());
    words.set_tight(lines::tight(l.tag));
    words.set_flip(lines::flips(l.tag));
    words.set_wide(["ru", "uk", "el", "bg"].contains(&l.tag));
    words.set_turn(words.get_turn() + 1);
    let names = std::iter::once(tr("Same as Windows")).chain(LANGUAGES.iter().map(|l| l.name.into()));
    data.set_languages(ModelRc::new(VecModel::from_iter(names)));
    true
}

pub fn id_of(pick: i32) -> u8 {
    usize::try_from(pick - 1).ok().and_then(|i| LANGUAGES.get(i)).map_or(0, |l| l.id)
}

#[cfg(test)]
pub fn all() -> Vec<(u8, &'static str)> {
    LANGUAGES.iter().skip(1).map(|l| (l.id, l.tag)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn holes(s: &str) -> usize {
        s.matches('{').count()
    }

    #[test]
    fn every_language_says_everything() {
        let mut bad = vec![];
        let all: std::collections::BTreeSet<String> = include_str!("../lang/english.txt").lines().map(|l| l.trim_end_matches('\r').to_string()).collect();
        for (i, l) in LANGUAGES.iter().enumerate().skip(1) {
            let own: HashMap<String, String> = serde_json::from_str(l.list).unwrap();
            bad.extend(all.iter().filter(|k| !own.contains_key(*k)).map(|k| format!("{} misses {k}", l.tag)));
            bad.extend(own.keys().filter(|k| !all.contains(*k)).map(|k| format!("{} has a stray {k}", l.tag)));
            for (k, v) in &own {
                if v.is_empty() || v.split('|').any(|f| holes(f) != holes(k)) {
                    bad.push(format!("{}: {k} => {v}", l.tag));
                }
            }
            assert_eq!(best(l.tag), i);
        }
        assert!(bad.is_empty(), "{bad:#?}");
        let mut ids: Vec<u8> = LANGUAGES.iter().map(|l| l.id).collect();
        ids.dedup();
        assert_eq!(ids.len(), LANGUAGES.len());
        assert_eq!((best("de-AT"), best("xx"), best("")), (1, ENGLISH, ENGLISH));
    }

    #[test]
    fn lines_break_in_the_right_places() {
        speak("ja");
        let says = |s: &str| pieces(s).join("|").replace('\u{a0}', "_");
        assert_eq!(says("画面、2560\u{a0}×\u{a0}1440 で動く。"), "画|面、|2560_×_1440_|で|動|く。");
        assert_eq!(says("Rivoli の色"), "Rivoli_|の|色_");
        speak("en");
    }

    #[test]
    fn sentences_come_apart_and_together() {
        assert_eq!(parts(&["Remove ", "?"], "Remove Inter?"), Some(vec!["Inter"]));
        assert_eq!(parts(&["", " is now ", ". Do you still want to put back ", "?"], "A is now B. Do you still want to put back C?"), Some(vec!["A", "B", "C"]));
        assert_eq!(parts(&["Remove ", "?"], "Remove ?"), None);
        let with = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(fill("{2} von {1}", "de", &with(&["9", "3"])), "3 von 9");
        assert_eq!(fill("{} minuta|{} minuty|{} minut", "pl", &with(&["22"])), "22 minuty");
        assert_eq!(fill("{} minuta|{} minuty|{} minut", "pl", &with(&["12"])), "12 minut");
        assert_eq!(fill("{} минута|{} минуты|{} минут", "ru", &with(&["21"])), "21 минута");
    }
}
