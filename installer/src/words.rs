use std::cell::RefCell;
use std::collections::HashMap;

use slint::Global;

use crate::{lines, Setup, Words};

const ENGLISH: &str = include_str!("../lang/english.txt");
macro_rules! languages {
    ($($tag:literal)*) => { &[("en", ENGLISH), $(($tag, include_str!(concat!("../lang/", $tag, ".txt")))),*] };
}
pub const LANGUAGES: &[(&str, &str)] = languages!("de" "fr" "es" "it" "pt-BR" "ru" "pl" "tr" "nl" "uk" "ja" "ko" "zh-Hans" "ar" "he");

thread_local!(static BOOK: RefCell<(&'static str, HashMap<&'static str, &'static str>)> = RefCell::new(("en", HashMap::new())));

fn open(tag: &str) -> &'static str {
    let (tag, own) = LANGUAGES[lines::best(tag, LANGUAGES.iter().map(|l| l.0))];
    BOOK.set((tag, ENGLISH.lines().zip(own.lines()).collect()));
    tag
}

// For a message without the window.
pub fn at_start(text: &str, why: &str) -> String {
    open(&lines::of_windows());
    fill(text, &[&tr(why)])
}

pub fn speak(ui: &Setup, tag: &str) {
    let tag = open(tag);
    let words = Words::get(ui);
    let font = lines::font(tag);
    if !font.is_empty() {
        words.set_text_font(font.into());
        words.set_head_font(font.into());
    }
    words.set_tight(lines::tight(tag));
    words.set_flip(lines::flips(tag));
    if let Some(mut beam) = ui.get_beam().to_rgba8().filter(|_| lines::flips(tag)) {
        let width = beam.width() as usize;
        beam.make_mut_slice().chunks_mut(width).for_each(<[_]>::reverse);
        ui.set_beam(slint::Image::from_rgba8(beam));
    }
    words.set_turn(words.get_turn() + 1);
}

pub fn now() -> &'static str {
    BOOK.with_borrow(|b| b.0)
}

pub fn tr(text: &str) -> String {
    let own: String = BOOK.with_borrow(|b| b.1.get(text).copied().unwrap_or(text).into());
    if lines::flips(now()) { lines::marked(own) } else { own }
}

pub fn fill(text: &str, with: &[&str]) -> String {
    let own = tr(text);
    let mut out = String::new();
    for (i, part) in own.split("{}").enumerate() {
        if i > 0 {
            out += with.get(i - 1).copied().unwrap_or_default();
        }
        out += part;
    }
    out
}

pub fn join(a: String, b: &str) -> String {
    let space = if lines::tight(now()) { "" } else { " " };
    if b.is_empty() {
        a
    } else {
        format!("{a}{space}{}", tr(b))
    }
}
