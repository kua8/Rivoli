use std::collections::HashMap;

use crate::{lines, words};

const EXACT_IS_PLENTY: usize = 3;
const MOST_GUESSES: usize = 4;

macro_rules! near {
    ($($tag:literal)*) => { &[$(($tag, include_str!(concat!("../near/", $tag, ".txt")))),*] };
}
const ENGLISH: &str = include_str!("../near/en.txt");
const NEAR: &[(&str, &str)] = near!("de" "fr" "es" "it" "pt-BR" "ru" "pl" "tr" "nl" "uk" "ja" "ko" "zh-Hans" "ar" "he");

#[derive(Default)]
pub struct Near {
    skip: Vec<String>,
    by_target: HashMap<&'static str, Vec<String>>,
}

fn split(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(without_the)
}

impl Near {
    pub fn open(tag: &str) -> Near {
        let mut near = Near::default();
        let own = NEAR.iter().find(|n| n.0 == tag).map(|n| n.1);
        let mut own = own.into_iter().flat_map(str::lines);
        for (at, row) in ENGLISH.lines().enumerate() {
            let more = words::plain(own.next().unwrap_or_default());
            if at == 0 {
                near.skip = split(row).chain(split(&more)).collect();
                continue;
            }
            let Some((targets, english)) = row.split_once(" = ") else { continue };
            for t in targets.split(' ') {
                near.by_target.entry(t).or_default().extend(split(english).chain(split(&more)));
            }
        }
        near
    }

    pub fn of(&self, target: &str) -> &[String] {
        self.by_target.get(target.replace(' ', "~").as_str()).map_or(&[], |w| w)
    }
}

pub struct Text {
    whole: String,
    name: Vec<String>,
    words: Vec<String>,
    near: Vec<String>,
    late: u32,
}

impl Text {
    pub fn new(names: &[&str], more: &str, near: &[String]) -> Text {
        let names: Vec<String> = names.iter().map(|n| words::plain(n)).collect();
        Text { whole: names[0].clone(), name: names.iter().flat_map(|n| split(n)).collect(), words: split(&words::plain(more)).collect(), near: near.to_vec(), late: 0 }
    }

    pub fn later(self) -> Text {
        Text { late: 5, ..self }
    }
}

fn without_the(w: &str) -> String {
    w.strip_prefix("ال").or(w.strip_prefix('ה')).filter(|r| r.chars().count() >= 3).unwrap_or(w).into()
}

fn unspaced(w: &str) -> bool {
    w.chars().any(|c| c >= '\u{2e80}')
}

fn alike(asked: &str, word: &str) -> bool {
    if unspaced(asked) || unspaced(word) {
        return unspaced(asked) && unspaced(word) && (word.contains(asked) || asked.contains(word));
    }
    // Arabic and Hebrew put "the", "in" and "and" onto the front of a word.
    if lines::from_right(asked) && asked.chars().count() >= 3 && word.contains(asked) {
        return true;
    }
    word.starts_with(asked) || (word.chars().count() >= 4 && asked.starts_with(word))
}

// Letters missing, added, changed or swapped. The end of the longer word is free, so half a word can be wrong too.
fn slips(asked: &str, word: &str, most: usize) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (asked.chars().collect(), word.chars().collect());
    if a.first() != b.first() && a.get(1) != b.get(1) || b.len() + most < a.len() {
        return false;
    }
    let mut rows: Vec<Vec<usize>> = vec![(0..=b.len()).collect()];
    for i in 1..=a.len() {
        let mut row = vec![i];
        for j in 1..=b.len() {
            let mut n = (rows[i - 1][j] + 1).min(row[j - 1] + 1).min(rows[i - 1][j - 1] + (a[i - 1] != b[j - 1]) as usize);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                n = n.min(rows[i - 2][j - 2] + 1);
            }
            row.push(n);
        }
        rows.push(row);
    }
    let last = &rows[a.len()];
    last[a.len().saturating_sub(1).min(b.len())..].iter().any(|n| *n <= most)
}

fn level(asked: &str, t: &Text) -> Option<u32> {
    let any = |all: &[String]| all.iter().any(|w| alike(asked, w));
    if any(&t.name) {
        Some(1)
    } else if any(&t.words) {
        Some(2)
    } else {
        any(&t.near).then_some(4)
    }
}

fn level_with_slips(asked: &str, t: &Text) -> Option<u32> {
    let most = match asked.chars().count() {
        _ if unspaced(asked) => return None,
        0..4 => return None,
        4..8 => 1,
        _ => 2,
    };
    let any = |all: &[String]| all.iter().any(|w| slips(asked, w, most));
    if any(&t.name) {
        Some(3)
    } else {
        (any(&t.words) || any(&t.near)).then_some(5)
    }
}

pub fn rank(query: &str, near: &Near, all: &[Text]) -> Vec<(u32, usize)> {
    let query = words::plain(query.trim());
    let mut asked: Vec<String> = split(&query).collect();
    if asked.iter().any(|a| !near.skip.contains(a)) {
        asked.retain(|a| !near.skip.contains(a));
    }
    let levels: Vec<Vec<Option<u32>>> = asked
        .iter()
        .filter_map(|a| {
            let plain: Vec<_> = all.iter().map(|t| level(a, t)).collect();
            if plain.iter().any(Option::is_some) {
                return Some(plain);
            }
            let slipped: Vec<_> = all.iter().map(|t| level_with_slips(a, t)).collect();
            // A word nothing knows says nothing about what was meant.
            slipped.iter().any(Option::is_some).then_some(slipped)
        })
        .collect();
    if levels.is_empty() {
        return vec![];
    }
    let spread: Vec<u32> = levels.iter().map(|l| l.iter().flatten().count() as u32).collect();
    let (mut hits, mut guesses) = (vec![], vec![]);
    for (i, t) in all.iter().enumerate() {
        let found: Vec<u32> = levels.iter().filter_map(|l| l[i]).collect();
        if found.len() == levels.len() {
            let whole = t.whole.starts_with(&query);
            hits.push((if whole { 3 * t.late } else { *found.iter().max().unwrap() * 10 + found.iter().sum::<u32>().min(9) } + t.late, i));
        } else if !found.is_empty() {
            // The rarer the word that fits, the more it says.
            let rare = levels.iter().zip(&spread).filter(|(l, _)| l[i].is_some()).map(|(_, n)| *n).min().unwrap_or(0);
            guesses.push((100 + 50 * (levels.len() - found.len()) as u32 + rare.min(40) + found[0].min(9) + t.late, i));
        }
    }
    if hits.len() < EXACT_IS_PLENTY {
        guesses.sort();
        guesses.truncate(MOST_GUESSES);
        hits.extend(guesses);
    }
    hits.sort();
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_list_has_the_same_rows() {
        let targets = ENGLISH.lines().count();
        for (tag, text) in NEAR {
            assert_eq!(text.lines().count(), targets, "{tag}");
            assert!(text.lines().all(|l| !l.trim().is_empty()), "{tag}");
        }
        let known: Vec<String> = crate::pages::PAGES
            .iter()
            .flat_map(|p| {
                p.parts
                    .iter()
                    .flat_map(|x| x.rows)
                    .filter_map(|r| if let crate::pages::Row::Win(n, ..) | crate::pages::Row::Run(n, ..) = r { Some(n.replace(' ', "~")) } else { None })
                    .chain([p.id.to_string()])
            })
            .chain(settings::kinds().map(|k| k.id.to_string()))
            .collect();
        for t in ENGLISH.lines().filter_map(|l| l.split_once(" = ")).flat_map(|l| l.0.split(' ')) {
            assert!(known.iter().any(|k| k == t), "{t} is nothing");
        }
    }

    #[test]
    fn slips_of_the_finger() {
        assert!(slips("brigthness", "brightness", 2) && slips("volme", "volume", 1) && slips("blutooth", "bluetooth", 2) && slips("resoltuion", "resolution", 2));
        assert!(!slips("mouse", "house", 0) && !slips("sound", "mouse", 1) && !slips("night", "right", 0));
    }
}
