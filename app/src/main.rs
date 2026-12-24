#![cfg_attr(not(test), windows_subsystem = "windows")]

mod carry;
mod lines;
mod looks;
mod pages;
mod seek;
mod update;
mod view;
mod win;
mod words;
mod work;

use std::cell::RefCell;
use std::panic::catch_unwind;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::time::Duration;

use history::Prefs;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use settings::things::{self, List};
use settings::Control;
use slint::{ComponentHandle, Global, Model, SharedString, Timer, TimerMode};
use work::Do;

slint::include_modules!();

pub const DARK: &str = "dark";
const HOME: &str = "RIVOLI_HOME";
pub const GOTO: &str = "--page";
const NO_MENU: &str = "--no-menu";
const MENU: [&str; 6] = ["display", "sound", "network", "devices", "update", "history"];
static STARTED: AtomicBool = AtomicBool::new(false);

fn folder() -> PathBuf {
    settings::home()
}

fn can_save(dir: &std::path::Path) -> bool {
    let probe = dir.join("can-save");
    std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&probe, "")).and_then(|_| std::fs::remove_file(&probe)).is_ok()
}

fn handle(window: &slint::Window) -> Option<isize> {
    match window.window_handle().window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

// The window only exists once the event loop is running.
fn round_when_open(ui: &App) {
    let weak = ui.as_weak();
    Timer::single_shot(Duration::from_millis(5), move || {
        let Some(ui) = weak.upgrade() else { return };
        match handle(ui.window()) {
            Some(hwnd) => {
                settings::admin::belongs_to(hwnd);
                win::round_corners(hwnd);
                let weak = ui.as_weak();
                win::on_sides(hwnd, move |go| {
                    let _ = weak.upgrade_in_event_loop(move |ui| match go {
                        win::Go::Turn(forward) => ui.invoke_travel(forward),
                        win::Go::Page(id) => go_to(&ui, &id),
                    });
                });
            }
            None => round_when_open(&ui),
        }
    });
}

fn load(ui: &App, list: List) {
    if !view::looking(ui, list) {
        return;
    }
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        settings::start_thread();
        let all = things::load(list);
        if let Err(e) = &all {
            work::log_problem(&folder(), &format!("{list:?}"), e);
        }
        let _ = weak.upgrade_in_event_loop(move |ui| view::got(&ui, list, all));
    });
}

fn work_on(ui: &App, job: view::Job, tell: Sender<Do>) {
    view::busy(ui, Some(&job));
    let data = Data::get(ui);
    let secret = data.get_secret();
    data.set_secret("".into());
    let (weak, secret) = (ui.as_weak(), secret.to_string());
    std::thread::spawn(move || {
        settings::start_thread();
        let picked = match job.act {
            things::Act::AddFont => settings::choose_font(),
            things::Act::AddApp => settings::choose_app(),
            _ => Some(job.thing.id.clone()),
        };
        let done = picked.map_or(Ok(String::new()), |id| things::act(job.act, &id, &secret));
        let _ = weak.upgrade_in_event_loop(move |ui| {
            view::busy(&ui, None);
            match done {
                Ok(more) if more.is_empty() => {}
                Ok(more) => view::say(&ui, &more, ""),
                Err(e) => {
                    work::log_problem(&folder(), &format!("{:?} {}", job.act, job.thing.name), &e);
                    let link = if settings::is_raw(&e) { view::link() } else { "" };
                    view::say(&ui, &format!("{}: {}", job.thing.name, settings::plain(&e)), link);
                }
            }
            if !matches!(
                job.act,
                things::Act::Explore
                    | things::Act::Queue
                    | things::Act::ProductKey
                    | things::Act::Recover
                    | things::Act::Defaults
                    | things::Act::ClearDns
                    | things::Act::FixNetwork
            ) {
                load(&ui, job.list);
            }
            match job.list {
                List::Nearby => load(&ui, List::Paired),
                List::Layouts => load(&ui, List::Keyboards),
                List::MoreLanguages => load(&ui, List::Languages),
                List::Languages if view::has(List::MoreLanguages) => load(&ui, List::MoreLanguages),
                List::Themes | List::Contrast | List::Looks => [List::Themes, List::Contrast, List::Looks].into_iter().for_each(|l| load(&ui, l)),
                _ => {}
            }
            let _ = tell.send(Do::Changed);
        });
    });
}

fn go_to(ui: &App, id: &str) {
    if pages::PAGES.iter().any(|p| p.id == id) && !Data::get(ui).get_question().open {
        ui.invoke_go(id.into());
    }
}

fn visit(ui: &App, id: &str) {
    view::turn(ui, id);
    for list in view::wanted() {
        load(ui, list);
    }
    if view::shows_states() {
        let weak = ui.as_weak();
        std::thread::spawn(move || {
            settings::start_thread();
            let all = settings::states();
            let _ = weak.upgrade_in_event_loop(move |ui| view::stated(&ui, all));
        });
    }
}

fn save_file(ui: &App) {
    let (weak, text, kind) = (ui.as_weak(), view::file_text(), words::tr("Settings file"));
    std::thread::spawn(move || {
        let Some(path) = settings::choose_where(&kind, "*.json", carry::NAME) else { return };
        let done = std::fs::write(&path, text);
        let _ = weak.upgrade_in_event_loop(move |ui| match done {
            Ok(()) => view::say(&ui, &format!("Saved as {}.", std::path::Path::new(&path).file_name().unwrap_or_default().to_string_lossy()), ""),
            Err(e) => {
                work::log_problem(&folder(), "saving a settings file", &e.to_string());
                view::say(&ui, "Windows couldn't save the file there.", "");
            }
        });
    });
}

fn load_file(ui: &App) {
    let (weak, kind) = (ui.as_weak(), words::tr("Settings file"));
    std::thread::spawn(move || {
        let Some(path) = settings::choose(&kind, "*.json") else { return };
        let file = carry::open(std::path::Path::new(&path));
        let _ = weak.upgrade_in_event_loop(move |ui| match file {
            Some(f) => view::compare(&ui, f),
            None => view::say(&ui, "That isn't a settings file from Rivoli.", ""),
        });
    });
}

const WINDOW: &str = "window.json";

fn place(ui: &App) {
    let Some((at, full)) = std::fs::read(folder().join(WINDOW)).ok().and_then(|b| serde_json::from_slice::<([i32; 4], bool)>(&b).ok()) else { return };
    let [x, y, w, h] = at;
    if !(win::on_a_screen(x + 40, y + 32) && win::on_a_screen(x + 240, y + 32)) {
        return;
    }
    ui.window().set_position(slint::PhysicalPosition::new(x, y));
    ui.window().set_size(slint::LogicalSize::new(w.clamp(900, 10000) as f32, h.clamp(600, 10000) as f32));
    ui.window().set_maximized(full);
}

fn remember_place(ui: &App) {
    let window = ui.window();
    let Some([x, y, w, h]) = handle(window).and_then(win::frame) else { return };
    let own = |n: i32| (n as f32 / window.scale_factor()).round() as i32;
    if let Ok(text) = serde_json::to_vec(&([x, y, own(w), own(h)], window.is_maximized())) {
        let _ = std::fs::write(folder().join(WINDOW), text);
    }
}

fn connect(ui: &App, tell: Sender<Do>) {
    let data = Data::get(ui);
    let (for_act, for_answer, for_news) = (tell.clone(), tell.clone(), tell.clone());
    let send = move |d: Do| {
        let _ = tell.send(d);
    };
    let (weak, s) = (ui.as_weak(), send.clone());
    data.on_flip(move |key: SharedString, on: bool| {
        view::flip_now(&key, on);
        let word = if on { "on" } else { "off" };
        if key == DARK {
            if let (Some(ui), 0) = (weak.upgrade(), view::prefs().mode) {
                Theme::get(&ui).set_dark(on);
            }
            return s(Do::Set(vec![("app_dark|".into(), word.into()), ("system_dark|".into(), word.into())]));
        }
        if let Some(Control::Switch { on: is, other }) = view::value(&key).map(|v| v.control) {
            if is != on {
                s(Do::Set(vec![(key.into(), other)]));
            }
        }
    });
    let s = send.clone();
    data.on_slide(move |key, at| {
        if view::value(&key).is_some_and(|v| v.level) {
            s(Do::Slide(key.into(), at.round().to_string()));
        }
    });
    let s = send.clone();
    data.on_slid(move |key, at| s(Do::Set(vec![(key.into(), at.round().to_string())])));
    let s = send.clone();
    data.on_choose(move |key, i| {
        let value = match view::value(&key).map(|v| v.control) {
            Some(Control::Pick(all)) => all.get(i as usize).map(|o| o.0.clone()),
            Some(Control::Tint) => settings::accent::COLOURS.get(i as usize).map(|c| c.0.into()),
            _ => None,
        };
        if let Some(value) = value {
            s(Do::Set(vec![(key.into(), value)]));
        }
    });
    let weak = ui.as_weak();
    let s = send.clone();
    data.on_open(move |link| {
        if let (Some(id), Some(ui)) = (link.strip_prefix(view::GO), weak.upgrade()) {
            view::leave(id);
            visit(&ui, id);
            s(Do::Look(id == "display"));
            return;
        }
        if let Some(file) = link.strip_prefix(view::RUN) {
            if let (false, Some(ui)) = (win::run(file), weak.upgrade()) {
                view::say(&ui, "Windows couldn't start that.", "");
            }
            return;
        }
        if let (false, Some(ui)) = (win::open(&link), weak.upgrade()) {
            view::say(&ui, "Windows couldn't open that page.", "");
        }
    });
    let (weak, s) = (ui.as_weak(), send.clone());
    data.on_travel(move |forward| {
        if let (Some(ui), Some(id)) = (weak.upgrade(), view::step(forward)) {
            visit(&ui, id);
            s(Do::Look(id == "display"));
        }
    });
    let (weak, s) = (ui.as_weak(), send.clone());
    data.on_act(move |key, second| {
        let Some(ui) = weak.upgrade() else { return };
        if key == view::FOLDER {
            if !win::open_folder(&folder()) {
                view::say(&ui, "That folder isn't there yet.", "");
            }
            return;
        }
        match key.as_str() {
            view::SAVE => return save_file(&ui),
            view::LOAD => return load_file(&ui),
            k if k.starts_with(view::FILE) => return s(Do::Set(view::from_file(k))),
            _ => {}
        }
        if let Some((list, thing)) = view::list_of(&key) {
            let Some(thing) = thing else { return load(&ui, list) };
            let act = if second { thing.also } else { thing.act };
            if let Some(job) = view::ask_first(&ui, view::Job { list, thing, act }) {
                work_on(&ui, job, for_act.clone());
            }
        } else if view::value(&key).is_some_and(|v| v.control == Control::Picture) {
            let (s, key) = (s.clone(), String::from(key));
            std::thread::spawn(move || {
                if let Some(file) = settings::choose_picture() {
                    s(Do::Set(vec![(key, file)]));
                }
            });
        }
    });
    let weak = ui.as_weak();
    data.on_look_at(move |i| {
        if let Some(ui) = weak.upgrade() {
            view::look_at(&ui, i as usize);
        }
    });
    data.on_search(|text| view::search(&text));
    data.on_seek(|text| view::seek(&text));
    let weak = ui.as_weak();
    data.on_jump(move |key| {
        let Some(ui) = weak.upgrade() else { return };
        let data = Data::get(&ui);
        match view::place_of(&ui, &key) {
            Some(page) => {
                data.invoke_open(page.into());
                data.set_spot(key);
            }
            None => data.invoke_open(key),
        }
    });
    let s = send.clone();
    data.on_pin(move |key, on| {
        if let Some(all) = view::pin(&key, on) {
            s(Do::Pins(all));
        }
    });
    let (weak, s) = (ui.as_weak(), send.clone());
    data.on_undo_last({
        let s = send.clone();
        move || s(Do::UndoLast)
    });
    data.on_undo_day(move |i| {
        let day = weak.upgrade().and_then(|ui| Data::get(&ui).get_days().row_data(i as usize));
        if let Some(day) = day {
            s(Do::UndoAll(day.items.iter().map(|c| c.id).collect()));
        }
    });
    let s = send.clone();
    data.on_undo(move |id| s(Do::Undo(id)));
    let s = send.clone();
    data.on_prefs(move |on, levels| s(Do::Prefs(Prefs { on, levels, ..view::prefs() })));
    let (weak, s) = (ui.as_weak(), send.clone());
    data.on_wear(move |look, mode| {
        let (look, mode) = (look as u8, mode as u8);
        if let Some(ui) = weak.upgrade() {
            view::wear(&ui, look, mode, view::windows_dark());
        }
        s(Do::Prefs(Prefs { look, mode, ..view::prefs() }));
    });
    let (weak, s) = (ui.as_weak(), send.clone());
    data.on_speak(move |pick| {
        let language = words::id_of(pick);
        if let Some(ui) = weak.upgrade() {
            view::speak(&ui, language);
        }
        s(Do::Prefs(Prefs { language, ..view::prefs() }));
    });
    let s = send.clone();
    data.on_clear(move || s(Do::Clear));
    let weak = ui.as_weak();
    data.on_show_only(move |which| {
        if let Some(ui) = weak.upgrade() {
            view::only(&ui, which);
        }
    });
    let weak = ui.as_weak();
    data.on_show_one(move |id| {
        if let Some(ui) = weak.upgrade() {
            if Data::get(&ui).get_view().id != "history" {
                view::leave("history");
                visit(&ui, "history");
            }
            view::only_one(&ui, id);
        }
    });
    let weak = ui.as_weak();
    data.on_more(move || {
        if let Some(ui) = weak.upgrade() {
            view::more(&ui);
        }
    });
    let s = send.clone();
    let weak = ui.as_weak();
    data.on_answer(move |yes| {
        let Some(ui) = weak.upgrade() else { return };
        match view::sure(&ui) {
            Some(job) if yes => work_on(&ui, job, for_answer.clone()),
            Some(_) => Data::get(&ui).set_secret("".into()),
            None => s(Do::Answer(yes)),
        }
    });
    let weak = ui.as_weak();
    data.on_dismiss(move || {
        if let Some(ui) = weak.upgrade() {
            view::say(&ui, "", "");
        }
    });

    let weak = ui.as_weak();
    data.on_news_look(move || {
        if let Some(ui) = weak.upgrade() {
            look_for_new(&ui, true);
        }
    });
    let weak = ui.as_weak();
    data.on_news_get(move || {
        if let Some(ui) = weak.upgrade() {
            get_new(&ui);
        }
    });
    let weak = ui.as_weak();
    data.on_news_later(move || {
        if let Some(ui) = weak.upgrade() {
            Data::get(&ui).set_news("".into());
        }
    });
    let weak = ui.as_weak();
    data.on_news_page(move || {
        if let (false, Some(ui)) = (win::open_page(&format!("{}latest", update::PAGE)), weak.upgrade()) {
            view::say(&ui, "Windows couldn't open that page.", "");
        }
    });
    let s = for_news;
    data.on_news_by_itself(move |on| drop(s.send(Do::Prefs(Prefs { by_hand: !on, ..view::prefs() }))));

    let weak = ui.as_weak();
    ui.on_minimize(move || {
        if let Some(ui) = weak.upgrade() {
            ui.window().set_minimized(true);
        }
    });
    let weak = ui.as_weak();
    ui.on_zoom(move || {
        if let Some(ui) = weak.upgrade() {
            ui.window().set_maximized(!ui.window().is_maximized());
        }
    });
    ui.on_quit(|| {
        let _ = slint::quit_event_loop();
    });
}

thread_local! {
    static NEW: RefCell<Option<update::New>> = const { RefCell::new(None) };
    static NEXT: RefCell<Option<update::Ready>> = const { RefCell::new(None) };
}

fn look_for_new(ui: &App, asked: bool) {
    if asked {
        view::news(ui, view::News::Looking);
    }
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        let found = update::look(&folder(), asked);
        if let Err(e) = &found {
            work::log_problem(&folder(), "looking for a new version", &e.detail);
        }
        let _ = weak.upgrade_in_event_loop(move |ui| {
            let news = match found {
                Ok(Some(new)) => {
                    let v = new.version.clone();
                    NEW.set(Some(new));
                    view::News::Here(v)
                }
                Ok(None) => view::News::None,
                Err(e) if asked => view::News::Failed(e.plain.into(), false),
                Err(_) => view::News::Quiet,
            };
            view::news(&ui, news);
        });
    });
}

fn get_new(ui: &App) {
    let Some(new) = NEW.with_borrow(Clone::clone) else { return };
    view::news(ui, view::News::Checking);
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        // What's known can be a day old, and a newer one may be out by now.
        let new = match update::look(&folder(), true) {
            Ok(Some(newest)) => newest,
            Ok(None) => {
                let _ = weak.upgrade_in_event_loop(|ui| view::news(&ui, view::News::None));
                return;
            }
            Err(e) => {
                work::log_problem(&folder(), "looking for a new version", &e.detail);
                new
            }
        };
        let v = new.version.clone();
        let _ = weak.upgrade_in_event_loop(move |ui| view::news(&ui, view::News::Getting(v, 0)));
        let last = std::cell::Cell::new(0);
        let far = |n| {
            if n != last.replace(n) {
                let v = new.version.clone();
                let _ = weak.upgrade_in_event_loop(move |ui| view::news(&ui, view::News::Getting(v, n)));
            }
        };
        let done = update::get(&folder(), &new, &far);
        let _ = weak.upgrade_in_event_loop(move |ui| match done {
            Ok(ready) => {
                view::news(&ui, view::News::Restarting);
                NEXT.set(Some(ready));
                Timer::single_shot(Duration::from_millis(900), || drop(slint::quit_event_loop()));
            }
            Err(e) => {
                work::log_problem(&folder(), "getting a new version", &e.detail);
                view::news(&ui, view::News::Failed(e.plain.into(), true));
            }
        });
    });
}

fn count_down(ui: &App) -> Timer {
    let weak = ui.as_weak();
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_secs(1), move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut q = Data::get(&ui).get_question();
        if q.open && q.seconds > 0 {
            q.seconds -= 1;
            Data::get(&ui).set_question(q);
        }
    });
    timer
}

// Icons are read on a thread of their own and appear as they come in.
fn read_faces(ui: &App) {
    thread_local!(static ASK: std::cell::OnceCell<Sender<(String, u32)>> = const { std::cell::OnceCell::new() });
    let wanted = view::wanted_faces();
    if wanted.is_empty() {
        return;
    }
    let side = (32. * ui.window().scale_factor()).round() as u32;
    let weak = ui.as_weak();
    ASK.with(|ask| {
        let ask = ask.get_or_init(|| {
            let (tell, inbox) = channel::<(String, u32)>();
            std::thread::spawn(move || {
                settings::faces::start_thread();
                while let Ok(first) = inbox.recv() {
                    let some = std::iter::once(first).chain(inbox.try_iter()).take(16);
                    let found: Vec<_> = some.filter_map(|(key, side)| settings::faces::find(&key, side).map(|f| (key, f))).collect();
                    if !found.is_empty() {
                        let _ = weak.upgrade_in_event_loop(move |ui| view::faced(&ui, found));
                    }
                }
            });
            tell
        });
        wanted.into_iter().for_each(|key| drop(ask.send((key, side))));
    });
}

// Fresh signal strength, only while someone is looking at it.
fn follow_signal(ui: &App) -> Timer {
    let weak = ui.as_weak();
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_secs(8), move || {
        let Some(ui) = weak.upgrade() else { return };
        if !view::on_networks() || !handle(ui.window()).is_some_and(win::in_front) {
            return;
        }
        let weak = ui.as_weak();
        std::thread::spawn(move || {
            settings::start_thread();
            if let Ok(all) = things::load(List::Networks) {
                let _ = weak.upgrade_in_event_loop(move |ui| {
                    if view::on_networks() {
                        view::again(&ui, List::Networks, all);
                    }
                });
            }
        });
    });
    timer
}

fn run() -> Result<(), slint::PlatformError> {
    slint::BackendSelector::new().backend_name("winit".into()).renderer_name("software".into()).select()?;
    let (tell, inbox) = channel();
    let ui = App::new()?;
    view::prepare(&ui);
    connect(&ui, tell.clone());
    let weak = ui.as_weak();
    let show = move |p: work::Picture| {
        let _ = weak.upgrade_in_event_loop(move |ui| {
            view::take(&ui, p);
            if !STARTED.swap(true, Ordering::Relaxed) {
                std::thread::spawn(|| update::sweep(&folder()));
                if !view::prefs().by_hand {
                    look_for_new(&ui, false);
                }
            }
        });
    };
    view::news(&ui, view::News::Quiet);
    match std::env::args().nth(1).as_deref() {
        Some(update::UPDATED) => view::say(&ui, view::UPDATED, ""),
        Some(update::FAILED) => view::say(&ui, "The update didn't work, so you still have the version from before. Try again later.", ""),
        _ if !can_save(&folder()) => view::say(&ui, "Rivoli can't save in its folder, so it forgets your history when it closes. Moving it to another folder fixes that.", ""),
        _ => {}
    }
    if let Some(id) = asked_page() {
        go_to(&ui, &id);
    }
    if std::env::var_os(HOME).is_none() {
        let items = MENU.map(|id| (words::tr(pages::page(id).name).to_string(), id));
        std::thread::spawn(move || win::menu(&items));
    }
    work::start(folder(), inbox, tell.clone(), show);
    place(&ui);
    let weak = ui.as_weak();
    ui.window().on_close_requested(move || {
        if let Some(ui) = weak.upgrade() {
            remember_place(&ui);
        }
        slint::CloseRequestResponse::HideWindow
    });
    ui.show()?;
    round_when_open(&ui);
    let _timers = (count_down(&ui), follow_signal(&ui));
    slint::run_event_loop()?;
    remember_place(&ui);
    ui.hide()?;
    let (done, wait) = channel();
    if tell.send(Do::Stop(done)).is_ok() {
        let _ = wait.recv_timeout(Duration::from_secs(8));
    }
    if let Some(ready) = NEXT.take() {
        win::step_aside();
        update::hand_over(ready).map_err(|e| slint::PlatformError::Other(format!("The new version didn't start. {e}")))?;
    }
    Ok(())
}

fn asked_page() -> Option<String> {
    let mut args = std::env::args().skip(1);
    (args.next()? == GOTO).then(|| args.next())?
}

fn main() {
    win::lock_down_libraries();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == settings::admin::FLAG) {
        std::process::exit(settings::admin::run(&args[1..]));
    }
    if args.first().is_some_and(|a| a == update::FINISH) {
        std::process::exit(update::finish(&args[1..]));
    }
    if args.first().is_some_and(|a| a == NO_MENU) {
        std::process::exit(win::menu(&[]).is_err() as i32);
    }
    if std::env::var_os(HOME).is_none() && !win::first_copy(asked_page().as_deref()) {
        return;
    }
    let problem = match catch_unwind(run) {
        Ok(Ok(())) => return,
        Ok(Err(e)) => e.to_string(),
        Err(_) => "Something unexpected went wrong.".into(),
    };
    win::fatal(&words::tr(&format!("Rivoli had to close. {problem}")));
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_menu_opens_real_pages() {
        for id in super::MENU {
            assert!(crate::pages::PAGES.iter().any(|p| p.id == id), "{id}");
        }
    }
}

#[cfg(test)]
mod shots;

#[cfg(test)]
mod live;
