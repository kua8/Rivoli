use slint::SharedString;
use windows::core::PWSTR;
use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};

pub fn tight(tag: &str) -> bool {
    tag == "ja" || tag.starts_with("zh")
}

// Letters of these languages follow each other without spaces, and a line may end after any of them.
pub fn pieces(text: &str, tag: &str) -> Vec<SharedString> {
    if !tight(tag) {
        return text.split(' ').filter(|w| !w.is_empty()).map(Into::into).collect();
    }
    const CLOSES: &str = "、。，．！？：）」』・ー”";
    const OPENS: &str = "（「『“";
    let mut out: Vec<String> = vec![];
    let mut before = ' ';
    for c in text.chars() {
        let latin = |c: char| c != ' ' && c < '\u{2000}';
        let joins = c == ' ' || c == '\u{a0}' || before == '\u{a0}' || CLOSES.contains(c) || OPENS.contains(before) || (latin(c) && latin(before));
        let shown = if c == ' ' { '\u{a0}' } else { c };
        match out.last_mut() {
            Some(last) if joins => last.push(shown),
            _ => out.push(shown.into()),
        }
        before = c;
    }
    if let Some(last) = out.last_mut().filter(|_| !CLOSES.contains(before)) {
        last.push('\u{a0}');
    }
    out.into_iter().map(Into::into).collect()
}

pub fn font(tag: &str) -> &'static str {
    match tag {
        "ja" => "Yu Gothic UI",
        "ko" => "Malgun Gothic",
        "zh-Hans" => "Microsoft YaHei UI",
        _ => "",
    }
}

pub fn of_windows() -> String {
    let (mut n, mut len) = (0, 0);
    let mut all = vec![];
    unsafe {
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut n, None, &mut len).is_ok() {
            all = vec![0u16; len as usize];
            let _ = GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut n, Some(PWSTR(all.as_mut_ptr())), &mut len);
        }
    }
    String::from_utf16_lossy(all.split(|c| *c == 0).next().unwrap_or_default())
}

// The place in `tags` that suits what Windows says, or the first.
pub fn best<'a>(tag: &str, mut tags: impl Iterator<Item = &'a str>) -> usize {
    let tag = tag.to_lowercase();
    let base = tag.split('-').next().unwrap_or_default();
    let want = match base {
        "zh" if ["hant", "tw", "hk", "mo"].iter().any(|x| tag.contains(x)) => "zh-hant",
        "zh" => "zh-hans",
        "pt" => "pt-br",
        "no" | "nn" => "nb",
        x => x,
    };
    tags.position(|l| l.to_lowercase() == want).unwrap_or(0)
}
