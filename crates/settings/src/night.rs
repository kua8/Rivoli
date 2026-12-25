use crate::win::*;
use crate::{kind, on_off_text, one, percent, slide, switch, Control, Kind};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_BINARY};

const STATE: &str = r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\default$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate";
const PLAN: &str =
    r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\default$windows.data.bluelightreduction.settings\windows.data.bluelightreduction.settings";
pub const KEYS: [&str; 2] = [STATE, PLAN];
const LINK: &str = "ms-settings:nightlight";

const START: [u8; 10] = [0x43, 0x42, 1, 0, 0x0a, 2, 1, 0, 0x2a, 6];
// How a new Windows has it, before night light was ever used.
const UNUSED: [u8; 13] = [0x43, 0x42, 1, 0, 0x0a, 2, 1, 0, 0x2a, 0x2a, 0, 0, 0];
const MIDDLE: [u8; 3] = [0x2a, 0x2b, 0x0e];
const INNER: [u8; 4] = [0x43, 0x42, 1, 0];
const COLDEST: i32 = 6500;
const WARMEST: i32 = 1200;
// Where the Windows slider stands until someone moves it.
const NORMAL: i32 = 48;
const HOURS: [(&str, &str); 5] =
    [("off", "Only by hand"), ("sun", "Sunset to sunrise"), ("20-7", "8 in the evening to 7"), ("21-7", "9 in the evening to 7"), ("22-7", "10 in the evening to 7")];

fn odd_blob() -> String {
    odd("night light", "its saved data looks different")
}

fn varint(b: &[u8], at: &mut usize) -> R<u64> {
    let mut v = 0u64;
    for i in 0..10 {
        let x = *b.get(*at).ok_or_else(odd_blob)?;
        *at += 1;
        v |= ((x & 127) as u64) << (7 * i);
        if x < 128 {
            return Ok(v);
        }
    }
    Err(odd_blob())
}

fn put_varint(out: &mut Vec<u8>, mut v: u64) {
    while v > 127 {
        out.push(v as u8 | 128);
        v >>= 7;
    }
    out.push(v as u8);
}

// When it was written, and what is inside.
fn open_up(b: &[u8]) -> R<(u64, Vec<u8>)> {
    if b == UNUSED {
        return Ok((0, [&INNER[..], &[0]].concat()));
    }
    if !b.starts_with(&START) {
        return Err(odd_blob());
    }
    let mut at = START.len();
    let when = varint(b, &mut at)?;
    if b.get(at..at + 3) != Some(&MIDDLE) {
        return Err(odd_blob());
    }
    at += 3;
    let n = varint(b, &mut at)? as usize;
    let inside = b.get(at..at + n).filter(|i| i.starts_with(&INNER) && i.ends_with(&[0])).ok_or_else(odd_blob)?;
    Ok((when, inside.to_vec()))
}

fn close_up(when: u64, inside: &[u8]) -> Vec<u8> {
    let mut out = START.to_vec();
    put_varint(&mut out, when);
    out.extend(MIDDLE);
    put_varint(&mut out, inside.len() as u64);
    out.extend(inside);
    out.extend([0; 3]);
    out
}

fn blob(key: &str) -> R<(u64, Vec<u8>)> {
    open_up(&reg_bytes(HKEY_CURRENT_USER, key, "Data").ok_or("Turn night light on once on the Windows page first, then it works here too.")?)
}

fn save(key: &str, before: u64, inside: &[u8]) -> R<()> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    // Windows ignores anything that isn't newer than what it has.
    reg_set(key, "Data", REG_BINARY, &close_up(now.max(before + 1), inside))
}

const ON: [u8; 2] = [0x10, 0];

fn is_on() -> R<bool> {
    Ok(blob(STATE)?.1[4..].starts_with(&ON))
}

fn turn(on: bool) -> R<()> {
    let (when, inside) = blob(STATE)?;
    let ticks = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() / 100) as u64 + 116_444_736_000_000_000;
    save(STATE, when, &switched(&inside, on, ticks)?)
}

// Windows also notes down the moment of the switch.
fn switched(inside: &[u8], on: bool, ticks: u64) -> R<Vec<u8>> {
    let rest = inside[4..].strip_prefix(&ON).unwrap_or(&inside[4..]);
    let mut out = INNER.to_vec();
    if on {
        out.extend(ON);
    }
    if rest.starts_with(&[0xd0, 0x0a]) && rest.get(3..5) == Some(&[0xc6, 0x14]) {
        let mut at = 5;
        varint(rest, &mut at)?;
        out.extend(&rest[..5]);
        put_varint(&mut out, ticks);
        out.extend(&rest[at..]);
    } else if rest == [0] {
        out.extend([0xd0, 0x0a, 2, 0xc6, 0x14]);
        put_varint(&mut out, ticks);
        out.push(0);
    } else {
        out.extend(rest);
    }
    Ok(out)
}

#[derive(Clone, Debug, PartialEq)]
struct Plan {
    by_itself: bool,
    by_hours: bool,
    from: (u8, u8),
    to: (u8, u8),
    warmth: Option<i32>,
    sunset: (u8, u8),
    sunrise: (u8, u8),
}

fn clock(b: &[u8], at: &mut usize) -> R<(u8, u8)> {
    let mut t = (0, 0);
    loop {
        let (kind, v) = (*b.get(*at).ok_or_else(odd_blob)?, b.get(*at + 1).copied());
        *at += 1;
        match kind {
            0 => return Ok(t),
            0x0e => t.0 = v.ok_or_else(odd_blob)?,
            0x2e => t.1 = v.ok_or_else(odd_blob)?,
            _ => return Err(odd_blob()),
        }
        *at += 1;
    }
}

fn put_clock(out: &mut Vec<u8>, id: u8, t: (u8, u8)) {
    out.extend([0xca, id]);
    if t.0 > 0 {
        out.extend([0x0e, t.0]);
    }
    if t.1 > 0 {
        out.extend([0x2e, t.1]);
    }
    out.push(0);
}

fn read_plan(inside: &[u8]) -> R<Plan> {
    let mut p = Plan { by_itself: false, by_hours: false, from: (0, 0), to: (0, 0), warmth: None, sunset: (0, 0), sunrise: (0, 0) };
    let mut at = 4;
    loop {
        let kind = *inside.get(at).ok_or_else(odd_blob)?;
        at += 1;
        if kind == 0 {
            return Ok(p);
        }
        if kind == 2 {
            p.by_itself = inside.get(at) == Some(&1);
            at += 1;
            continue;
        }
        let id = *inside.get(at).ok_or_else(odd_blob)?;
        at += 1;
        match (kind, id) {
            (0xc2, 0x0a) => {
                p.by_hours = inside.get(at) == Some(&0);
                at += 1;
            }
            (0xca, 0x14) => p.from = clock(inside, &mut at)?,
            (0xca, 0x1e) => p.to = clock(inside, &mut at)?,
            (0xca, 0x32) => p.sunset = clock(inside, &mut at)?,
            (0xca, 0x3c) => p.sunrise = clock(inside, &mut at)?,
            (0xcf, 0x28) => {
                let v = varint(inside, &mut at)?;
                p.warmth = Some((v >> 1) as i32 ^ -((v & 1) as i32));
            }
            _ => return Err(odd_blob()),
        }
    }
}

fn write_plan(p: &Plan) -> Vec<u8> {
    let mut out = INNER.to_vec();
    if p.by_itself {
        out.extend([2, 1]);
    }
    if p.by_hours {
        out.extend([0xc2, 0x0a, 0]);
    }
    put_clock(&mut out, 0x14, p.from);
    put_clock(&mut out, 0x1e, p.to);
    if let Some(k) = p.warmth {
        out.extend([0xcf, 0x28]);
        put_varint(&mut out, ((k << 1) ^ (k >> 31)) as u64);
    }
    put_clock(&mut out, 0x32, p.sunset);
    put_clock(&mut out, 0x3c, p.sunrise);
    out.push(0);
    out
}

fn plan() -> R<Plan> {
    read_plan(&blob(PLAN)?.1)
}

fn change(f: impl FnOnce(&mut Plan)) -> R<()> {
    let (when, inside) = blob(PLAN)?;
    let mut p = read_plan(&inside)?;
    f(&mut p);
    save(PLAN, when, &write_plan(&p))
}

fn hours(p: &Plan) -> String {
    match p {
        Plan { by_itself: false, .. } => "off".into(),
        Plan { by_hours: false, .. } => "sun".into(),
        p => {
            let t = |t: (u8, u8)| if t.1 == 0 { t.0.to_string() } else { format!("{}:{:02}", t.0, t.1) };
            format!("{}-{}", t(p.from), t(p.to))
        }
    }
}

fn set_hours(v: &str) -> R<()> {
    let t = |t: &str| {
        let (h, m) = t.split_once(':').unwrap_or((t, "0"));
        Some((h.parse().ok().filter(|h| *h < 24)?, m.parse().ok().filter(|m| *m < 60)?))
    };
    let both = v.split_once('-').and_then(|(a, b)| Some((t(a)?, t(b)?)));
    if both.is_none() && v != "off" && v != "sun" {
        return Err(odd("night light", v));
    }
    let was = plan()?.by_itself;
    change(|p| {
        p.by_itself = v != "off";
        p.by_hours = both.is_some();
        if let Some((from, to)) = both {
            (p.from, p.to) = (from, to);
        }
    })?;
    // What the schedule switched on would stay on without it.
    if was && v == "off" && is_on()? {
        turn(false)?;
    }
    Ok(())
}

fn show_hours(v: &str) -> String {
    HOURS.iter().find(|h| h.0 == v).map_or_else(|| v.replace('-', " to "), |h| h.1.into())
}

fn strength(k: Option<i32>) -> i32 {
    let Some(k) = k else { return NORMAL };
    ((COLDEST - k) as f32 * 100. / (COLDEST - WARMEST) as f32).round().clamp(0., 100.) as i32
}

const fn level(k: Kind) -> Kind {
    Kind { level: true, ..k }
}

pub const KINDS: &[Kind] = &[
    kind!("night", "Night light", "warm orange blue light evening screen", LINK, || one(on_off(is_on()?)), |_, v| turn(v == "on"), on_off_text, switch),
    level(kind!(
        "night_warm",
        "Night light strength",
        "warm orange blue light color temperature",
        LINK,
        || one(strength(plan()?.warmth).to_string()),
        |_, v| {
            let v = num(v)?.min(100) as i32;
            change(|p| p.warmth = Some(COLDEST - (v as f32 * (COLDEST - WARMEST) as f32 / 100.).round() as i32))
        },
        percent,
        slide::<0, 100>
    )),
    kind!("night_when", "Night light by itself", "schedule sunset sunrise evening warm", LINK, || one(hours(&plan()?)), |_, v| set_hours(v), show_hours, |_, v| {
        let mut all: Vec<(String, String)> = HOURS.iter().map(|h| (h.0.into(), h.1.into())).collect();
        if !all.iter().any(|a| a.0 == v) {
            all.push((v.into(), show_hours(v)));
        }
        Control::Pick(all)
    }),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap()).collect()
    }

    #[test]
    fn what_windows_wrote_comes_out_the_same() {
        let state = hex("434201000A0201002A06F8B88CD9062A2B0E1343420100D00A02C6148098EC85BEB6E3EE0100000000");
        let (when, inside) = open_up(&state).unwrap();
        assert_eq!(close_up(when, &inside), state);
        let on = switched(&inside, true, 134_000_000_000_000_000).unwrap();
        assert!(on[4..].starts_with(&ON) && on.ends_with(&[0]));
        assert_eq!(switched(&on, false, 134_111_442_078_010_368).unwrap(), switched(&inside, false, 134_111_442_078_010_368).unwrap());
        let mut at = 9;
        assert_eq!(varint(&switched(&inside, false, 77).unwrap(), &mut at).unwrap(), 77);
        let saved = hex("434201000A0201002A0698C6E1D6062A2B0E1543420100CA140E1500CA1E0E0700CA3200CA3C0000000000");
        let (when, inside) = open_up(&saved).unwrap();
        let p = read_plan(&inside).unwrap();
        assert_eq!((p.from, p.to, hours(&p).as_str(), strength(p.warmth)), ((21, 0), (7, 0), "off", 48));
        assert_eq!(close_up(when, &write_plan(&p)), saved);
        let all = Plan { by_itself: true, by_hours: true, from: (22, 30), to: (0, 0), warmth: Some(4832), sunset: (16, 5), sunrise: (8, 0) };
        assert_eq!(read_plan(&write_plan(&all)).unwrap(), all);
        assert!(open_up(&saved[..20]).is_err());
    }

    #[test]
    fn a_new_windows_has_it_off() {
        let (when, inside) = open_up(&hex("434201000A0201002A2A000000")).unwrap();
        assert!(when == 0 && !inside[4..].starts_with(&ON));
        let p = read_plan(&inside).unwrap();
        assert_eq!((hours(&p).as_str(), strength(p.warmth)), ("off", 48));
        // Switched on and off again, it looks like what Windows itself writes.
        let ticks = 134_111_442_078_010_368;
        let on = switched(&inside, true, ticks).unwrap();
        assert!(on[4..].starts_with(&ON));
        let (_, theirs) = open_up(&hex("434201000A0201002A06F8B88CD9062A2B0E1343420100D00A02C6148098EC85BEB6E3EE0100000000")).unwrap();
        assert_eq!(switched(&on, false, ticks).unwrap(), switched(&theirs, false, ticks).unwrap());
    }
}
