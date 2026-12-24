#![cfg_attr(not(test), windows_subsystem = "windows")]

#[allow(dead_code)]
#[path = "../../app/src/lines.rs"]
mod lines;
mod packet;
mod setup;
mod win;
mod words;

use std::cell::Cell;
use std::cmp::Ordering;
use std::process::{exit, Command};
use std::rc::Rc;
use std::time::Duration;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use setup::{Oops, Parts, Places, Step};
use slint::{CloseRequestResponse, Color, ComponentHandle, Global, ModelRc, Timer, VecModel};
use words::{fill, join, tr};

slint::include_modules!();

fn colour(c: u32) -> Color {
    Color::from_rgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

fn dress(ui: &Setup) {
    let theme = Theme::get(ui);
    theme.set_night(Palette {
        bg: colour(0x000000),
        rim: colour(0x1b1b1e),
        tray: colour(0x18181b),
        card: colour(0x0c0c0e),
        lift: colour(0x1c1c20),
        pill: colour(0x27272b),
        pill_hover: colour(0x36363b),
        line: colour(0x2a2a2e),
        text: colour(0xffffff),
        soft: colour(0x9a9fab),
        blue: colour(0x5b5cff),
        blue_wash: colour(0x17183a),
    });
    theme.on_words(|s, _| ModelRc::new(VecModel::from(lines::pieces(&s, words::now()))));
    Words::get(ui).on_t(|s, _| tr(&s).into());
}

struct Say<'a> {
    lead: &'a str,
    rest: &'a str,
    note: &'a str,
    main: &'a str,
    other: &'a str,
}

fn say(ui: &Setup, stage: Stage, s: Say) {
    ui.set_lead(tr(s.lead).into());
    ui.set_rest(tr(s.rest).into());
    ui.set_note(tr(s.note).into());
    ui.set_main(tr(s.main).into());
    ui.set_other(tr(s.other).into());
    ui.set_stage(stage);
}

struct Facts {
    version: String,
    had: Option<String>,
    open: bool,
    size: usize,
}

fn welcome(ui: &Setup, f: &Facts) {
    let new = &f.version;
    let closes = if f.open { "Rivoli is open, so it closes first." } else { "" };
    let (lead, rest, note, main) = match &f.had {
        None => ("Rivoli".to_string(), "is Windows Settings, rebuilt to be quick.", fill("Just for you, so no admin needed. It takes {} MB.", &[&f.size.to_string()]), "Install"),
        Some(old) => match setup::newer(new, old) {
            Ordering::Greater => (
                format!("Rivoli {new}"),
                "is ready.",
                join(fill("You have {}. Your history and looks stay.", &[&if old.is_empty() { tr("an older one") } else { old.clone() }]), closes),
                "Update",
            ),
            Ordering::Equal => (format!("Rivoli {new}"), "is installed.", join(tr("Install it again if something broke. Your history and looks stay."), closes), "Install again"),
            Ordering::Less => (
                "A newer Rivoli".into(),
                "is here.",
                join(fill("You have {}, and this is {}. Going back can confuse a newer history.", &[old, new]), closes),
                "Install the older one",
            ),
        },
    };
    say(ui, Stage::Ready, Say { lead: &lead, rest, note: &note, main, other: "" });
}

fn goodbye(ui: &Setup, open: bool) {
    let note = join(tr("Your Windows settings stay as they are."), if open { "Rivoli is open, so it closes first." } else { "" });
    say(ui, Stage::Ready, Say { lead: "Remove Rivoli?", rest: "Nothing else changes.", note: &note, main: "Remove", other: "Keep it" });
}

fn follow(ui: &Setup, removing: bool, step: Step) {
    let (text, at) = match step {
        Step::Closing if removing => ("Making sure it's closed", 0.15),
        Step::Unpacking => ("Unpacking", 0.12),
        Step::Closing => ("Making sure it's closed", 0.3),
        Step::Copying => ("Putting Rivoli in place", 0.55),
        Step::Linking => ("Adding it to the Start menu", 0.8),
        Step::Listing if !removing => ("Telling Windows it's here", 0.94),
        Step::Removing => ("Taking Rivoli out", 0.5),
        Step::Forgetting => ("Deleting its history", 0.75),
        Step::Listing => ("Tidying up", 0.94),
    };
    ui.set_step(tr(text).into());
    ui.set_power(if removing { 1. - at } else { at });
}

fn finish(ui: &Setup, removing: bool, done: Result<(), Oops>) {
    let on = done.is_ok() != removing;
    ui.set_power(if on { 1. } else { 0. });
    ui.set_whole(on);
    match done {
        Ok(()) if removing => {
            let note = if ui.get_option() { "Its history is gone too." } else { "Its history is kept, in case you come back." };
            say(ui, Stage::Done, Say { lead: "Rivoli is gone.", rest: "Thanks for trying it.", note, main: "Close", other: "" })
        }
        Ok(()) => say(
            ui,
            Stage::Done,
            Say { lead: "Rivoli is on.", rest: "Find it in the Start menu.", note: "Press the Windows key and type Rivoli.", main: "Open Rivoli", other: "Close" },
        ),
        Err(e) => {
            let log = if setup::log(&e) { "The details are in Rivoli-Setup.log in your temp folder." } else { "" };
            say(
                ui,
                Stage::Failed,
                Say {
                    lead: "That didn't work.",
                    rest: if removing { "Rivoli isn't fully removed." } else { "Nothing was changed." },
                    note: &join(tr(&e.plain), log),
                    main: "Try again",
                    other: "Close",
                },
            )
        }
    }
}

fn begin(ui: &Setup, removing: bool) {
    ui.set_stage(Stage::Busy);
    ui.set_lead(tr(if removing { "Removing" } else { "Installing" }).into());
    ui.set_rest(tr("Rivoli.").into());
    ui.set_step("".into());
    if removing {
        ui.set_whole(false);
    }
}

fn work(ui: &Setup, removing: bool, busy: &Rc<Cell<bool>>) {
    busy.set(true);
    let option = ui.get_option();
    begin(ui, removing);
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        win::start_thread();
        // Long enough to read each step.
        let pause = if win::motion() { 380 } else { 0 };
        let step = |s| {
            let _ = weak.upgrade_in_event_loop(move |ui| follow(&ui, removing, s));
            std::thread::sleep(Duration::from_millis(pause));
        };
        let done = act(removing, option, &step);
        let _ = weak.upgrade_in_event_loop(move |ui| {
            ui.invoke_finished(done.is_ok(), done.as_ref().err().map_or("", |e| &e.plain).into(), done.as_ref().err().map_or("", |e| &e.detail).into())
        });
    });
}

fn act(removing: bool, option: bool, step: &dyn Fn(Step)) -> Result<(), Oops> {
    let places = Places::real()?;
    if removing {
        return setup::uninstall(&places, option, step);
    }
    let parts = Parts::inside().ok_or(Oops { plain: "This setup has no Rivoli inside. Download it again.".into(), detail: "no parts".into() })?;
    setup::install(&places, &parts, option, step)
}

fn handle(window: &slint::Window) -> Option<isize> {
    match window.window_handle().window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

fn round_when_open(ui: &Setup) {
    let weak = ui.as_weak();
    Timer::single_shot(Duration::from_millis(5), move || {
        let Some(ui) = weak.upgrade() else { return };
        match handle(ui.window()) {
            Some(hwnd) => win::dress(hwnd),
            None => round_when_open(&ui),
        }
    });
}

fn prepare(ui: &Setup, removing: bool) {
    dress(ui);
    ui.set_removing(removing);
    ui.set_power(if removing { 1. } else { 0. });
    ui.set_whole(removing);
    ui.set_option_text(tr(if removing { "Delete its history too" } else { "Put an icon on the desktop" }).into());
}

fn run(removing: bool) -> Result<(), slint::PlatformError> {
    slint::BackendSelector::new().backend_name("winit".into()).renderer_name("software".into()).select()?;
    let ui = Setup::new()?;
    Theme::get(&ui).set_motion(win::motion());
    words::speak(&ui, &lines::of_windows());
    prepare(&ui, removing);
    win::start_thread();
    let places = Places::real().map_err(|e| slint::PlatformError::Other(e.plain))?;
    if removing {
        goodbye(&ui, win::is_open(&places.exe()));
    } else if let Some(parts) = Parts::inside() {
        ui.set_option(places.on_desktop());
        let size = [parts.app, parts.remover].iter().map(|p| u64::from_le_bytes(p[..8].try_into().unwrap()) as usize).sum::<usize>().div_ceil(1 << 20);
        welcome(&ui, &Facts { version: parts.version, had: places.installed(), open: win::is_open(&places.exe()), size });
    }

    let busy = Rc::new(Cell::new(false));
    let (weak, b) = (ui.as_weak(), busy.clone());
    ui.on_finished(move |ok, plain, detail| {
        b.set(false);
        let Some(ui) = weak.upgrade() else { return };
        finish(&ui, removing, if ok { Ok(()) } else { Err(Oops { plain: plain.into(), detail: detail.into() }) });
    });
    let (weak, b, exe) = (ui.as_weak(), busy.clone(), places.exe());
    ui.on_go(move || {
        let Some(ui) = weak.upgrade() else { return };
        match ui.get_stage() {
            Stage::Ready | Stage::Failed => work(&ui, removing, &b),
            Stage::Busy => {}
            Stage::Done => {
                if !removing {
                    let _ = Command::new(&exe).current_dir(exe.parent().unwrap_or(&exe)).spawn();
                }
                let _ = slint::quit_event_loop();
            }
        }
    });
    let b = busy.clone();
    ui.on_quit(move || {
        if !b.get() {
            let _ = slint::quit_event_loop();
        }
    });
    ui.window().on_close_requested(move || if busy.get() { CloseRequestResponse::KeepWindowShown } else { CloseRequestResponse::HideWindow });
    let weak = ui.as_weak();
    ui.on_minimize(move || {
        if let Some(ui) = weak.upgrade() {
            ui.window().set_minimized(true);
        }
    });
    ui.show()?;
    round_when_open(&ui);
    slint::run_event_loop()?;
    ui.hide()
}

fn start() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    let removing = has("--uninstall") || Parts::inside().is_none();
    if removing {
        match Places::real().map(|p| setup::step_outside(&p, &args)) {
            Ok(Ok(true)) => return 0,
            Ok(Err(e)) => {
                win::fatal(&words::at_start("Rivoli couldn't start removing itself. {}", &e.to_string()));
                return 1;
            }
            _ => {}
        }
    }
    if has("--quiet") {
        win::start_thread();
        let desktop = !removing && Places::real().is_ok_and(|p| p.on_desktop());
        return match act(removing, desktop, &|_| {}) {
            Ok(()) => 0,
            Err(e) => {
                setup::log(&e);
                1
            }
        };
    }
    if !win::first_copy() {
        return 0;
    }
    if let Err(e) = run(removing) {
        win::fatal(&words::at_start("The setup had to close. {}", &e.to_string()));
        return 1;
    }
    0
}

fn main() {
    win::lock_down_libraries();
    let code = start();
    setup::sweep();
    exit(code);
}

#[cfg(test)]
mod tests;
