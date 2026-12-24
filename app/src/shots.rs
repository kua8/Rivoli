use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use history::{By, Entry};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{LogicalPosition, PhysicalSize, Rgb8Pixel};

use crate::work::{Ask, Picture, Shown};
use crate::*;

static CLOCK: AtomicU64 = AtomicU64::new(0);

struct Offscreen(Rc<MinimalSoftwareWindow>);

impl Platform for Offscreen {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }
    fn duration_since_start(&self) -> Duration {
        Duration::from_millis(CLOCK.load(Ordering::Relaxed))
    }
}

struct Stage {
    window: Rc<MinimalSoftwareWindow>,
    size: (u32, u32),
    out: PathBuf,
}

impl Stage {
    fn settle(&self) -> Vec<Rgb8Pixel> {
        let mut px = vec![Rgb8Pixel::default(); (self.size.0 * self.size.1) as usize];
        for _ in 0..30 {
            CLOCK.fetch_add(100, Ordering::Relaxed);
            slint::platform::update_timers_and_animations();
            self.window.request_redraw();
            self.window.draw_if_needed(|r| {
                r.render(&mut px, self.size.0 as usize);
            });
        }
        px
    }
    fn resize(&mut self, w: f32, h: f32, scale: f32) {
        self.size = ((w * scale) as u32, (h * scale) as u32);
        self.window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: scale });
        self.window.set_size(PhysicalSize::new(self.size.0, self.size.1));
        self.settle();
    }
    fn idle_redraws(&self) -> u32 {
        let mut px = vec![Rgb8Pixel::default(); (self.size.0 * self.size.1) as usize];
        let mut n = 0;
        for _ in 0..500 {
            CLOCK.fetch_add(10, Ordering::Relaxed);
            slint::platform::update_timers_and_animations();
            n += self.window.draw_if_needed(|r| {
                r.render(&mut px, self.size.0 as usize);
            }) as u32;
        }
        n
    }
    fn shot(&self, name: &str) {
        let px = self.settle();
        let file = std::fs::File::create(self.out.join(format!("{name}.png"))).unwrap();
        let mut e = png::Encoder::new(file, self.size.0, self.size.1);
        e.set_color(png::ColorType::Rgb);
        let bytes: Vec<u8> = px.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
        e.write_header().unwrap().write_image_data(&bytes).unwrap();
    }
    fn click(&self, x: f32, y: f32) {
        let (position, button) = (LogicalPosition::new(x, y), PointerEventButton::Left);
        self.window.dispatch_event(WindowEvent::PointerMoved { position });
        self.window.dispatch_event(WindowEvent::PointerPressed { position, button });
        self.window.dispatch_event(WindowEvent::PointerReleased { position, button });
        self.settle();
    }
    fn over(&self, x: f32, y: f32) {
        self.window.dispatch_event(WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
        self.settle();
    }
    fn keys(&self, text: &str) {
        for c in text.chars() {
            self.window.dispatch_event(WindowEvent::KeyPressed { text: c.into() });
            self.window.dispatch_event(WindowEvent::KeyReleased { text: c.into() });
        }
        self.settle();
    }
}

fn values() -> Vec<Shown> {
    let mut out = vec![];
    for kind in settings::kinds() {
        for v in settings::read(kind).unwrap_or_default() {
            let part = v.key.split_once('|').unwrap().1.to_string();
            out.push(Shown {
                id: kind.id,
                name: kind.name,
                text: (kind.show)(&v.value),
                control: (kind.control)(&part, &v.value),
                words: kind.words,
                link: kind.link,
                level: kind.level,
                key: v.key,
                place: v.place,
                value: v.value,
            });
        }
    }
    out
}

fn sample(values: &[Shown]) -> Vec<Entry> {
    let made = [
        ("app_dark", "off", "Off", By::Away, 60 * 60 * 24 * 3),
        ("power_mode", "x", "Best power efficiency", By::Outside, 60 * 60 * 26),
        ("pointer_speed", "8", "8", By::Outside, 60 * 60 * 25),
        ("screen_timeout", "300", "5 minutes", By::Away, 400),
        ("speaker", "x", "Speakers", By::Outside, 300),
        ("scaling", "125", "125%", By::Rivoli, 200),
        ("resolution", "1920x1080", "1920 × 1080", By::Rivoli, 150),
        ("refresh_rate", "60", "60 Hz", By::Outside, 100),
    ];
    made.iter()
        .enumerate()
        .filter_map(|(i, (id, old, old_text, by, ago))| {
            let v = values.iter().find(|v| v.id == *id)?;
            Some(Entry {
                id: i as i32 + 1,
                at: work::now() - ago,
                by: *by,
                key: v.key.clone(),
                name: v.name.into(),
                place: v.place.clone(),
                old: old.to_string(),
                new: v.value.clone(),
                old_text: old_text.to_string(),
                new_text: if *id == "speaker" { "Headphones".into() } else { v.text.clone() },
                undone: *id == "scaling",
            })
        })
        .collect()
}

fn open() -> (App, Stage, Picture) {
    let out = PathBuf::from(std::env::var("RIVOLI_SHOTS").expect("RIVOLI_SHOTS"));
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Offscreen(window.clone()))).unwrap();
    settings::start_thread();
    let ui = App::new().unwrap();
    let (tell, _inbox) = channel();
    view::prepare(&ui);
    connect(&ui, tell);
    ui.show().unwrap();
    let values = values();
    let full = Picture {
        notice_link: "",
        entries: sample(&values),
        values,
        screens: settings::display::screens().unwrap(),
        prefs: Prefs { on: true, levels: false, look: 0, mode: 0, by_hand: false, language: 0 },
        pins: None,
        ask: None,
        notice: None,
        beat: 0,
    };
    view::take(&ui, full.clone());
    (ui, Stage { window, size: (0, 0), out }, full)
}

#[test]
#[ignore = "writes the pictures in docs/images"]
fn draw_readme() {
    let (ui, mut s, _) = open();
    let theme = Theme::get(&ui);
    s.resize(900., 600., 1.5);
    for (page, dark, name) in [("home", true, "home-dark"), ("home", false, "home-light"), ("history", true, "history")] {
        theme.set_dark(dark);
        view::turn(&ui, page);
        s.shot(name);
    }
    s.resize(1120., 760., 1.);
    theme.set_dark(true);
    view::turn(&ui, "skin");
    s.shot("looks");
}

#[test]
#[ignore = "reads this PC's settings and writes pictures"]
fn draw_news_and_lists() {
    let (ui, mut s, _) = open();
    let theme = Theme::get(&ui);
    for dark in [true, false] {
        theme.set_dark(dark);
        let tag = if dark { "dark" } else { "light" };
        s.resize(1120., 1500., 1.5);
        view::turn(&ui, "display");
        s.shot(&format!("display-{tag}"));
        s.click(960., LIST);
        s.shot(&format!("list-{tag}"));
        s.over(960., LIST + 78.);
        s.shot(&format!("list-over-{tag}"));
        s.keys("\u{1b}");
        s.resize(900., 600., 1.5);
        for (name, news) in [
            ("quiet", view::News::Quiet),
            ("here", view::News::Here("0.2.0".into())),
            ("getting", view::News::Getting("0.2.0".into(), 42)),
            ("failed", view::News::Failed("The download didn't match what GitHub has, so it wasn't used. Try again.".into(), true)),
        ] {
            view::news(&ui, news);
            view::turn(&ui, "home");
            s.shot(&format!("news-{name}-{tag}"));
        }
        let notice = || Data::get(&ui).get_notice().to_string();
        view::news(&ui, view::News::Quiet);
        view::say(&ui, view::UPDATED, "");
        view::news(&ui, view::News::Here("0.9.0".into()));
        assert_eq!(notice(), "");
        view::say(&ui, "Windows couldn't open that page.", "");
        view::news(&ui, view::News::Here("0.9.0".into()));
        assert!(!notice().is_empty());
        s.shot(&format!("one-bar-{tag}"));
        view::news(&ui, view::News::Checking);
        s.shot(&format!("one-bar-checking-{tag}"));
        view::say(&ui, "", "");
        view::news(&ui, view::News::Here("0.2.0".into()));
        s.resize(900., 1300., 1.5);
        view::turn(&ui, "rivoli");
        s.shot(&format!("about-{tag}"));
        view::news(&ui, view::News::Quiet);
    }
}

const LIST: f32 = 1310.;

#[test]
#[ignore = "reads this PC's settings and writes pictures"]
fn draw_every_screen() {
    every_screen(&[("", 1120., 760., 1.)]);
}

#[test]
#[ignore = "reads this PC's settings and writes pictures"]
fn draw_small_screens() {
    every_screen(&[("-small", 900., 600., 1.), ("-150", 900., 600., 1.5)]);
}

#[test]
#[ignore = "reads this PC's settings and writes pictures"]
fn draw_sharp_screens() {
    every_screen(&[("-200", 900., 600., 2.)]);
}

fn fill(ui: &App, scale: f32) {
    for page in [
        "network",
        "installed",
        "devices",
        "storage",
        "update",
        "fonts",
        "keyboards",
        "features",
        "about",
        "time",
        "startup",
        "captions",
        "languages",
        "sound",
        "touchpad",
        "pen",
        "cameras",
        "cards",
        "themes",
        "accounts",
        "apps",
    ] {
        view::turn(ui, page);
        for list in view::wanted() {
            view::got(ui, list, settings::things::load(list));
        }
    }
    view::stated(ui, settings::states());
    for page in pages::PAGES.iter().map(|p| p.id) {
        view::turn(ui, page);
    }
    let (keys, t) = (view::wanted_faces(), std::time::Instant::now());
    let n = keys.len();
    let mut none = vec![];
    let mut found = vec![];
    for key in keys {
        match settings::faces::find(&key, (32. * scale) as u32) {
            Some(f) => found.push((key, f)),
            None => none.push(key),
        }
    }
    println!("{n} icons in {:?}, none for {none:#?}", t.elapsed());
    view::faced(ui, found);
}

fn every_screen(sizes: &[(&str, f32, f32, f32)]) {
    let (ui, mut s, _) = open();
    let theme = Theme::get(&ui);
    for &(tag, w, h, scale) in sizes {
        s.resize(w, h, scale);
        for dark in [true, false] {
            theme.set_dark(dark);
            let tag = format!("{}{tag}", if dark { "dark" } else { "light" });
            let some = ["home", "display", "history", "system", "sound", "mouse", "personalization", "network", "devices", "installed", "rivoli", "skin", "themes"];
            let all: Vec<&str> = pages::PAGES.iter().map(|p| p.id).collect();
            fill(&ui, scale);
            for page in if w > 1000. { all } else { some.to_vec() } {
                view::turn(&ui, page);
                s.shot(&format!("{page}-{tag}"));
                assert_eq!(s.idle_redraws(), 0, "{page} keeps redrawing");
            }
        }
    }
}

#[test]
#[ignore = "reads this PC's settings and writes pictures"]
fn draw_looks_and_lists() {
    let (ui, mut s, full) = open();
    let theme = Theme::get(&ui);
    s.resize(1120., 760., 1.);
    for look in 0..8 {
        view::take(&ui, Picture { prefs: Prefs { look, ..full.prefs }, ..full.clone() });
        for dark in [true, false] {
            theme.set_dark(dark);
            for page in ["home", "sound", "skin", "rivoli"] {
                view::turn(&ui, page);
                s.shot(&format!("look{look}-{page}-{}", if dark { "dark" } else { "light" }));
            }
        }
    }
    view::take(&ui, full.clone());
    theme.set_dark(true);
    fill(&ui, 1.);
    s.resize(1120., 1500., 1.);
    for page in ["installed", "startup", "notifications", "permissions", "sound", "display", "display", "languages", "rivoli", "accounts", "apps", "privacy", "access", "network"] {
        view::turn(&ui, page);
        s.shot(&format!("tall-{page}"));
    }
    s.resize(1120., 760., 1.);
    view::take(&ui, Picture { entries: vec![], ..full.clone() });
    view::turn(&ui, "home");
    s.shot("home-empty");
    view::turn(&ui, "history");
    s.shot("history-empty");
    view::turn(&ui, "sound");
    s.settle();
    s.click(940., 283.);
    s.shot("list");
    s.keys("\u{1b}");
    for i in 0..16 {
        s.keys("\t");
        if [1, 13, 14, 15].contains(&i) {
            s.shot(&format!("focus-{i}"));
        }
    }
    let ask = Some(Ask::Keep { name: "Refresh rate".into(), text: "144 Hz".into() });
    view::take(
        &ui,
        Picture {
            ask,
            notice_link: "ms-settings:sound",
            notice: Some("Default speaker wasn't changed. Windows kept it at FxSound Speakers. Another app may have changed it straight back.".into()),
            ..full.clone()
        },
    );
    s.shot("ask");
    view::take(&ui, full);
    Data::get(&ui).set_notice("".into());
    s.click(500., 32.);
    s.keys("screen");
    s.shot("search");
    s.keys("zz");
    s.shot("search-none");
}

#[test]
#[ignore = "reads this PC's settings and writes pictures"]
fn draw_languages() {
    let (ui, mut s, full) = open();
    let only = std::env::var("RIVOLI_LANGUAGE").ok();
    for (id, tag) in words::all() {
        if only.as_deref().is_some_and(|o| o != tag) {
            continue;
        }
        view::take(&ui, Picture { prefs: Prefs { language: id, ..full.prefs }, ..full.clone() });
        let all: Vec<&str> = pages::PAGES.iter().map(|p| p.id).collect();
        s.resize(900., 600., 1.);
        for page in &all {
            view::turn(&ui, page);
            for list in view::wanted() {
                view::got(&ui, list, settings::things::load(list));
            }
            s.settle();
        }
        view::stated(&ui, settings::states());
        let file = crate::carry::read(br#"{"rivoli_settings":1,"settings":{"app_dark|":"off","text_size|":"125","access|webcam":"off","x|":""}}"#).unwrap();
        view::compare(&ui, file);
        for (tag2, w, h) in [("small", 900., 600.), ("tall", 1120., 1700.)] {
            s.resize(w, h, 1.);
            for page in if w < 1000. { vec!["home", "history", "display", "skin", "carry"] } else { vec!["display", "privacy", "taskbar", "rivoli", "accounts", "mouse", "sound", "update"] }
            {
                view::turn(&ui, page);
                s.shot(&format!("{tag}-{tag2}-{page}"));
            }
        }
        s.resize(1120., 760., 1.);
        view::turn(&ui, "sound");
        s.settle();
        s.click(if crate::lines::flips(tag) { 180. } else { 940. }, 283.);
        s.shot(&format!("{tag}-list"));
        s.keys("\u{1b}");
        words::MISSING.with_borrow_mut(|m| {
            println!("{tag} has no words for {m:#?}");
            m.clear();
        });
    }
}

#[test]
#[ignore = "writes pictures"]
fn draw_rings() {
    let (_ui, mut s, _) = open();
    for (name, scale) in [("100", 1.), ("125", 1.25), ("150", 1.5), ("175", 1.75), ("200", 2.)] {
        s.resize(1120., 760., scale);
        s.click(560., 32.);
        s.shot(&format!("ring-{name}"));
    }
}

#[test]
#[ignore = "reads this PC's settings and writes pictures"]
fn draw_pins() {
    let (ui, mut s, full) = open();
    s.resize(1120., 760., 1.);
    view::turn(&ui, "history");
    for (x, name) in [(300., "all"), (424., "here"), (530., "outside")] {
        s.click(x, 160.);
        s.shot(&format!("filter-{name}"));
    }
    view::take(&ui, Picture { entries: full.entries.iter().filter(|e| e.by == history::By::Rivoli).cloned().collect(), ..full.clone() });
    s.shot("filter-none");
    view::only(&ui, 0);
    let made = |id: i32, kind: &str, old: &str| {
        let v = full.values.iter().find(|v| v.id == kind).unwrap();
        Entry { id, key: v.key.clone(), name: v.name.into(), old: old.into(), new: v.value.clone(), old_text: "Off".into(), new_text: v.text.clone(), undone: false, ..full.entries[0].clone() }
    };
    let mut two = vec![made(1, "snap", "x"), made(2, "tips", "x")];
    two[0].undone = true;
    view::take(&ui, Picture { entries: two, ..full.clone() });
    assert!(Data::get(&ui).get_days().iter().all(|d| d.several));
    s.shot("day-two");
    let some = vec![made(1, "snap", "x"), made(2, "tips", "x"), made(3, "transparency", "x")];
    view::take(&ui, Picture { entries: some.clone(), ..full.clone() });
    s.shot("day");
    view::only_one(&ui, 2);
    assert_eq!(Data::get(&ui).get_days().iter().map(|d| d.items.row_count()).sum::<usize>(), 1);
    s.shot("one");
    view::only_one(&ui, -1);
    assert_eq!(Data::get(&ui).get_one(), "");
    view::take(&ui, Picture { entries: some, ask: Some(Ask::All(vec![1])), ..full.clone() });
    s.shot("day-ask");
    view::take(&ui, Picture { notice: Some("Windows updated to 26300.10253 since last time, and 3 settings are different now.".into()), notice_link: "page:history", ..full.clone() });
    s.shot("updated");
    view::say(&ui, "", "");
    view::take(&ui, full.clone());
    view::turn(&ui, "carry");
    s.shot("carry");
    let mut file = crate::carry::read(view::file_text().as_bytes()).unwrap();
    println!("saves {file:#?}");
    view::compare(&ui, file.clone());
    s.shot("carry-same");
    for (key, x) in [("app_dark|", "off"), ("text_size|", "125"), ("taskbar_align|", "0"), ("dev_mode|", "off"), ("access|webcam", "off"), ("accent|", "e81123"), ("nothing|", "1")] {
        file.insert(key.into(), x.into());
    }
    view::compare(&ui, file);
    s.resize(1120., 1000., 1.);
    s.shot("carry-different");
    let all = view::from_file(view::USE_ALL);
    assert!(all.len() >= 4 && !all.iter().any(|x| x.0 == "dev_mode|"), "{all:?}");
    assert_eq!(view::from_file("file:dev_mode|"), [("dev_mode|".to_string(), "off".to_string())]);
    assert!(view::from_file("file:nothing|").is_empty());
    s.resize(1120., 1500., 1.);
    let screen = format!("resolution|{}", full.screens[0].path);
    let pins = ["volume|", "dark", "page:mouse", "ms-settings:family-group", "run:osk.exe", &screen, "gone|"].map(String::from).to_vec();
    view::take(&ui, Picture { pins: Some(pins), ..full.clone() });
    view::turn(&ui, "home");
    s.shot("pins");
    view::turn(&ui, "system");
    s.settle();
    s.shot("pins-system");
    view::turn(&ui, "sound");
    s.over(312., 283.);
    s.shot("pins-hover");
    s.over(312., 283. + 64.);
    s.shot("pins-hover-on");
    view::take(&ui, Picture { pins: Some(vec![]), entries: vec![], ..full.clone() });
    view::turn(&ui, "home");
    s.shot("pins-none");
    assert_eq!(view::pin("volume|", true), Some(vec!["volume|".to_string()]));
    assert_eq!(view::pin("do:Fonts|x", true), None);
    assert_eq!(view::pin("volume|", false), None);
}

#[test]
#[ignore = "writes pictures"]
fn draw_seek() {
    let (ui, mut s, _) = open();
    let ctrl: slint::SharedString = slint::platform::Key::Control.into();
    let ask = |s: &Stage, text: &str| {
        s.window.dispatch_event(WindowEvent::KeyPressed { text: ctrl.clone() });
        s.keys("f");
        s.window.dispatch_event(WindowEvent::KeyReleased { text: ctrl.clone() });
        s.keys(text);
    };
    let press = |s: &Stage, k: slint::platform::Key| {
        s.window.dispatch_event(WindowEvent::KeyPressed { text: k.into() });
        s.window.dispatch_event(WindowEvent::KeyReleased { text: k.into() });
    };
    s.resize(1120., 760., 1.);
    view::turn(&ui, "mouse");
    let undone = std::rc::Rc::new(std::cell::Cell::new(0));
    let n = undone.clone();
    Data::get(&ui).on_undo_last(move || n.set(n.get() + 1));
    let undo = |s: &Stage| {
        s.window.dispatch_event(WindowEvent::KeyPressed { text: ctrl.clone() });
        s.keys("z");
        s.window.dispatch_event(WindowEvent::KeyReleased { text: ctrl.clone() });
    };
    undo(&s);
    assert_eq!(undone.get(), 1);
    ask(&s, "");
    undo(&s);
    assert_eq!(undone.get(), 1);
    s.shot("seek-empty");
    s.keys("screen too yellow");
    s.shot("seek-yellow");
    press(&s, slint::platform::Key::Escape);
    s.shot("seek-closed");
    for (i, q) in ["loud", "hz", "brigthness", "slow internet", "zzzz", "s"].iter().enumerate() {
        s.resize(900., 600., 1.);
        ask(&s, q);
        s.shot(&format!("seek-{i}"));
        press(&s, slint::platform::Key::Escape);
        s.settle();
    }
    ask(&s, "aim");
    press(&s, slint::platform::Key::Return);
    let mut px = vec![Rgb8Pixel::default(); (s.size.0 * s.size.1) as usize];
    for _ in 0..12 {
        CLOCK.fetch_add(50, Ordering::Relaxed);
        slint::platform::update_timers_and_animations();
        s.window.request_redraw();
        s.window.draw_if_needed(|r| {
            r.render(&mut px, s.size.0 as usize);
        });
    }
    let file = std::fs::File::create(s.out.join("seek-jumped.png")).unwrap();
    let mut e = png::Encoder::new(file, s.size.0, s.size.1);
    e.set_color(png::ColorType::Rgb);
    e.write_header().unwrap().write_image_data(&px.iter().flat_map(|p| [p.r, p.g, p.b]).collect::<Vec<_>>()).unwrap();
}
