// SPDX-License-Identifier: GPL-3.0-only
//! Between the window and the vault: clicks go one way, the view comes back.

use crate::clipboard::Copier;
use crate::codes;
use crate::desk;
use crate::guide::{Hole, Memory, Progress, veil};
use goreecloud_vault_app::vault::{
    self, Ask, Capture, CodesLock, Effect, Give, Setting, Vault, View,
};
use goreecloud_vault_passwords::Kinds;
use slint::winit_030::winit::event::{ElementState, WindowEvent};
use slint::winit_030::winit::keyboard::Key;
use slint::winit_030::{EventResult, WinitWindowAccessor};
use slint::{ComponentHandle, Global, ModelRc, SharedString, VecModel};
use std::cell::Cell as Flag;
use std::rc::Rc;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;

slint::include_modules!();

pub fn model<T: Clone + 'static>(items: impl IntoIterator<Item = T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from_iter(items))
}

pub fn cells(text: &str) -> impl Iterator<Item = Cell> {
    text.chars().zip(1..).map(|(c, number)| Cell {
        ch: SharedString::from(c),
        number: slint::format!("{number}"),
        kind: match c {
            c if c.is_ascii_digit() => 1,
            c if !c.is_alphanumeric() => 2,
            _ => 0,
        },
    })
}

fn lines(lines: &[vault::Line]) -> ModelRc<Line> {
    model(lines.iter().map(|line| Line {
        title: (&line.title).into(),
        text: (&line.text).into(),
    }))
}

/// In the order in which the window lists them.
const CAPTURES: [Capture; 3] = [Capture::Block, Capture::UntilLocked, Capture::Always];

/// Long enough to see how something went before a tip comes over it.
const READ: Duration = Duration::from_secs(4);
/// Until the page is there and drawn, and then until its button said where it is.
const DRAWN: Duration = Duration::from_millis(80);
const TIPS: i32 = 3;

/// Whether a tip may come now. It never covers a secret, or what Vault just said.
fn is_free(app: &App) -> bool {
    let (state, guide) = (State::get(app), Guide::get(app));
    let seen = state.get_in_front() || !state.get_covered_when_left();
    guide.get_tip() < TIPS
        && guide.get_step() == 0
        && state.get_place() == Place::Open
        && state.get_step() == 0
        && desk::has_buttons(app)
        && !state.get_password_shown()
        && seen
}

/// Take away the tip, if there is one, and bring the next if its button is there.
fn offer_tip(app: &App) {
    let guide = Guide::get(app);
    guide.set_shown(false);
    guide.set_veil(slint::Image::default());
    guide.set_spot(Spot::default());
    guide.set_copies(-1);
    let turn = guide.get_turn().wrapping_add(1);
    guide.set_turn(turn);
    if !is_free(app) {
        return;
    }
    let said = !State::get(app).get_note().is_empty();
    let wait = if said { READ } else { DRAWN };
    later(app, turn, wait, move |app| {
        let guide = Guide::get(app);
        guide.set_asked(guide.get_asked().wrapping_add(1));
        later(app, turn, DRAWN, show_tip);
    });
}

/// Unless something else happened meanwhile, which has a turn of its own.
fn later(app: &App, turn: i32, wait: Duration, then: impl FnOnce(&App) + 'static) {
    let app = app.as_weak();
    slint::Timer::single_shot(wait, move || {
        if let Some(app) = app.upgrade()
            && Guide::get(&app).get_turn() == turn
            && is_free(&app)
        {
            then(&app);
        }
    });
}

fn show_tip(app: &App) {
    let guide = Guide::get(app);
    let spot = guide.get_spot();
    if spot.width <= 0.0 {
        return;
    }
    let Ok(page) = app.window().take_snapshot() else {
        return;
    };
    let scale = app.window().scale_factor();
    let around = 6.0;
    let hole = Hole {
        left: (spot.x - around) * scale,
        top: (spot.y - around) * scale,
        right: (spot.x + spot.width + around) * scale,
        bottom: (spot.y + spot.height + around) * scale,
        round: 18.0 * scale,
    };
    guide.set_veil(slint::Image::from_rgba8(veil(&page, hole, scale)));
    guide.set_shown(true);
}

/// `form` is the number of the form that the window shows already.
fn show(app: &App, view: &View, form: u32) {
    Theme::get(app).set_dark(view.dark);
    let (state, guide) = (State::get(app), Guide::get(app));
    // The third bolt of a new vault, and not only the first look at a vault that is locked.
    let last_bolt = state.get_place() == Place::SettingUp && state.get_step() == 3;
    if last_bolt && !state.get_replacing() && view.place == vault::Place::Locked {
        guide.invoke_go(2);
    }
    if guide.get_step() == 4 && view.page == vault::Page::Edit {
        guide.invoke_go(5); // the form is what they chose
    }
    state.set_place(match view.place {
        vault::Place::SettingUp => Place::SettingUp,
        vault::Place::Locked => Place::Locked,
        vault::Place::Open => Place::Open,
        vault::Place::OldFile => Place::OldFile,
    });
    state.set_page(match view.page {
        vault::Page::Passwords => Page::Passwords,
        vault::Page::Edit => Page::Edit,
        vault::Page::Backups => Page::Backups,
        vault::Page::Settings => Page::Settings,
        vault::Page::Found => Page::Found,
        vault::Page::Moved => Page::Moved,
        vault::Page::Share => Page::Share,
        vault::Page::CodesIn => Page::CodesIn,
        vault::Page::CodesFirst => Page::CodesFirst,
        vault::Page::CodesMoved => Page::CodesMoved,
        vault::Page::Screenshots => Page::Screenshots,
    });
    state.set_step(view.step.into());
    state.set_replacing(view.replacing);
    state.set_groups(model(view.groups.iter().map(|group| group.as_str().into())));
    let picked = view.picked.as_ref();
    state.set_picked_id(picked.map_or(-1, |(id, _)| *id as i32));
    state.set_total(view.total as i32);
    let fresh = view.fresh.as_ref().map_or("", |fresh| fresh.as_str());
    state.set_fresh(model(cells(fresh)));
    state.set_editing(view.editing);
    state.set_backups(lines(&view.backups));
    state.set_copies(lines(&view.copies));
    state.set_picked_copy(view.picked_copy as i32);
    state.set_lock_after(view.lock_after as i32);
    state.set_clear_after(view.clear_after as i32);
    state.set_labs_dot(view.labs_dot);
    let number = |capture| CAPTURES.iter().position(|&c| c == capture).unwrap_or(0) as i32;
    state.set_screenshots(number(view.screenshots));
    state.set_secret_screenshots(number(view.secret_screenshots));
    state.set_covered_when_left(view.covered_when_left());
    if view.form != form || view.place != vault::Place::Open {
        let picked = picked.filter(|_| view.editing).map(|(_, picked)| picked);
        let fill = |text: fn(&vault::Picked) -> &String| {
            picked.map_or_else(SharedString::default, |picked| text(picked).into())
        };
        state.set_form_name(fill(|p| &p.name));
        state.set_form_user(fill(|p| &p.user));
        state.set_form_site(fill(|p| &p.site));
        state.set_form_note(fill(|p| &p.note));
    }
    desk::show(app, view);
    codes::show(app, view);
    offer_tip(app);
}

/// Setting up and the tips. Only this side stores how far somebody is.
fn guide(app: &App, memory: Memory) {
    let guide = Guide::get(app);
    let Progress { step, tip, begun } = memory.read();
    guide.set_step(step);
    guide.set_tip(tip);
    guide.set_begun(begun);
    let weak = app.as_weak();
    guide.on_keep(move || {
        if let Some(app) = weak.upgrade() {
            let guide = Guide::get(&app);
            memory.write(Progress {
                step: guide.get_step(),
                tip: guide.get_tip(),
                begun: guide.get_begun(),
            });
        }
    });
    let weak = app.as_weak();
    guide.on_offer(move || {
        if let Some(app) = weak.upgrade() {
            offer_tip(&app);
        }
    });
}

fn connect(app: &App, asks: &Sender<Ask>) {
    let state = State::get(app);
    let send = {
        let asks = asks.clone();
        move |ask: Ask| {
            let _ = asks.send(ask); // the vault is gone only when the program ends
        }
    };
    // Checking a passphrase or a key takes a moment.
    let slow = {
        let (send, app) = (send.clone(), app.as_weak());
        move |ask: Ask| {
            if let Some(app) = app.upgrade() {
                State::get(&app).set_busy(true);
            }
            send(ask);
        }
    };
    let typed = |text: SharedString| vault::Secret::new(text.to_string());
    macro_rules! on {
        ($on:ident, $send:ident, |$($arg:ident),+| $ask:expr) => {{
            let send = $send.clone();
            state.$on(move |$($arg),+| send($ask));
        }};
        ($on:ident, $send:ident, $ask:expr) => {{
            let send = $send.clone();
            state.$on(move || send($ask));
        }};
    }
    on!(on_unlock, slow, |text, by_key| Ask::Unlock(
        typed(text),
        by_key
    ));
    on!(on_choose, slow, |text| Ask::Choose(typed(text)));
    on!(on_confirm, slow, |text| Ask::Confirm(typed(text)));
    on!(on_restore, slow, Ask::Restore);
    on!(on_lock, send, Ask::Lock);
    on!(on_wrote_it_down, send, Ask::WroteItDown);
    on!(on_typed, send, |text| Ask::Typed(typed(text)));
    on!(on_back_a_step, send, Ask::BackAStep);
    on!(on_go, send, |page| Ask::Go(match page {
        Page::Passwords => vault::Page::Passwords,
        Page::Edit => vault::Page::Edit,
        Page::Backups => vault::Page::Backups,
        Page::Settings => vault::Page::Settings,
        Page::Screenshots => vault::Page::Screenshots,
        // Vault opens these itself, and nobody goes there.
        Page::Found => vault::Page::Found,
        Page::Moved => vault::Page::Moved,
        Page::Share => vault::Page::Share,
        Page::CodesIn => vault::Page::CodesIn,
        Page::CodesFirst => vault::Page::CodesFirst,
        Page::CodesMoved => vault::Page::CodesMoved,
    }));
    on!(on_pick, send, |id| Ask::Pick(id as u32));
    on!(on_edit, send, |existing| Ask::Edit(existing));
    on!(on_make_another, send, |length, letters, digits, symbols| {
        let kinds = Kinds {
            letters,
            digits,
            symbols,
        };
        Ask::MakeAnother(length as usize, kinds)
    });
    on!(on_save, send, |name, user, site, note| {
        Ask::Save([name, user, site, note].map(String::from))
    });
    on!(on_remove, send, Ask::Remove);
    on!(on_share, send, Ask::Share);
    on!(on_copy_shared, send, |at| Ask::CopyShared(match at {
        0 => Give::Network,
        1 => Give::Password,
        _ => Give::Both,
    }));
    on!(on_bring_in, slow, |folders| Ask::BringIn(folders));
    on!(on_back_up, send, Ask::BackUp);
    on!(on_pick_copy, send, |index| Ask::PickCopy(index as usize));
    on!(on_leave_closed, send, Ask::LeaveClosed);
    on!(on_change_lock_after, send, Ask::Setting(Setting::LockAfter));
    on!(on_set_lock_after, send, |minutes| {
        Ask::Setting(Setting::Lock(minutes.max(0) as u64))
    });
    on!(
        on_change_clear_after,
        send,
        Ask::Setting(Setting::ClearAfter)
    );
    on!(on_change_labs_dot, send, Ask::Setting(Setting::LabsDot));
    on!(
        on_change_appearance,
        send,
        Ask::Setting(Setting::Appearance)
    );
    let capture = |at: i32| CAPTURES.get(at as usize).copied().unwrap_or_default();
    on!(on_allow_screenshots, send, |at| {
        Ask::Setting(Setting::Screenshots(capture(at)))
    });
    on!(on_allow_secret_screenshots, send, |at| {
        Ask::Setting(Setting::SecretScreenshots(capture(at)))
    });
    on!(on_touched, send, Ask::Touch);
}

/// The typeface in which 0 and O, or 1 and l, are easiest to tell apart. Without
/// one, Slint takes the usual one.
fn fixed_width() -> SharedString {
    let mut fonts = fontique::Collection::new(fontique::CollectionOptions::default());
    let mut families = fonts.generic_families(fontique::GenericFamily::Monospace);
    let first = families.next();
    drop(families);
    let name = first.and_then(|id| fonts.family_name(id));
    name.unwrap_or_default().into()
}

/// Long enough that the click which brings the window back is over, so that it
/// does not press something that nobody could see.
const UNCOVER: Duration = Duration::from_millis(150);

/// Tell the window whether it is the one that somebody uses, and when they want to
/// search. The toolkit passes a key on only if something on the page can get it.
fn watch_front(app: &App) {
    let weak = app.as_weak();
    let front = Rc::new(Flag::new(true));
    let control = Flag::new(false);
    app.window().on_winit_window_event(move |_, event| {
        match event {
            WindowEvent::ModifiersChanged(now) => control.set(now.state().control_key()),
            WindowEvent::KeyboardInput { event, .. }
                if control.get()
                    && event.state == ElementState::Pressed
                    && matches!(&event.logical_key, Key::Character(c) if c.eq_ignore_ascii_case("f"))
                    && weak.upgrade().is_some_and(|app| app.invoke_look()) =>
            {
                return EventResult::PreventDefault;
            }
            _ => {}
        }
        if let WindowEvent::Focused(now) = *event {
            front.set(now);
            let set = |weak: &slint::Weak<App>, now| {
                if let Some(app) = weak.upgrade() {
                    State::get(&app).set_in_front(now);
                    if now {
                        offer_tip(&app); // perhaps it had to wait for this
                    }
                }
            };
            if now {
                let (weak, front) = (weak.clone(), front.clone());
                slint::Timer::single_shot(UNCOVER, move || set(&weak, front.get()));
            } else {
                set(&weak, false);
                codes::look_away();
            }
        }
        EventResult::Propagate
    });
}

/// Time for the bolts to slide back.
const OPENING: Duration = Duration::from_millis(430);

fn arrive(app: &App, view: View, form: u32, opened: bool) {
    let state = State::get(app);
    state.set_busy(false);
    if !opened {
        state.set_opening(false);
        show(app, &view, form);
        return;
    }
    state.set_note(SharedString::default());
    state.set_opening(true);
    let app = app.as_weak();
    slint::Timer::single_shot(OPENING, move || {
        // If something else arrived meanwhile, this view is no longer true.
        if let Some(app) = app.upgrade()
            && State::get(&app).get_opening()
        {
            State::get(&app).set_opening(false);
            show(&app, &view, form);
        }
    });
}

/// Without the vault behind it, the window would only look as if it worked.
struct CloseWithMe;

impl Drop for CloseWithMe {
    fn drop(&mut self) {
        let _ = slint::quit_event_loop(); // or the window was closed already
    }
}

pub fn run(mut vault: Vault, memory: Memory) -> Result<(), String> {
    let failed = |error: slint::PlatformError| format!("The window could not be opened: {error}");
    let app = App::new().map_err(failed)?;
    State::get(&app).set_version(env!("CARGO_PKG_VERSION").into());
    Theme::get(&app).set_mono(fixed_width());
    guide(&app, memory);
    show(&app, vault.view(), 0);
    watch_front(&app);
    let (asks, asked) = channel();
    connect(&app, &asks);
    desk::connect(&app, &asks);
    codes::connect(&app, &asks);
    drop(asks); // the window holds the only senders
    let window = app.as_weak();
    let worker = std::thread::spawn(move || {
        let _close = CloseWithMe;
        let copier = Copier::start();
        let mut form = 0;
        loop {
            let ask = match asked.recv_timeout(Duration::from_secs(1)) {
                Ok(ask) => ask,
                Err(RecvTimeoutError::Timeout) => Ask::Tick,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            let quiet = matches!(ask, Ask::Tick | Ask::Touch);
            let was = vault.view().place;
            let sharing = vault.view().shared.is_some();
            if let Effect::Copy(text, seconds) = vault.handle(ask) {
                copier.copy(text, seconds);
            }
            let view = vault.view().clone();
            // Sharing a Wi-Fi ends by itself, while nobody does anything.
            if quiet && view.place == was && view.shared.is_some() == sharing {
                // The codes change by themselves, too, and only they are sent.
                let codes = view.codes;
                let open = codes.lock == CodesLock::Open;
                if open
                    && window
                        .upgrade_in_event_loop(move |app| codes::tick(&app, codes))
                        .is_err()
                {
                    return; // the window was closed
                }
                continue;
            }
            let shown = std::mem::replace(&mut form, view.form);
            let opened = was == vault::Place::Locked && view.place == vault::Place::Open;
            let sent = window.upgrade_in_event_loop(move |app| arrive(&app, view, shown, opened));
            if sent.is_err() {
                return; // the window was closed
            }
        }
    });
    let ended = app.run();
    desk::end();
    codes::end();
    drop(app);
    let worked = worker.join();
    ended.map_err(failed)?;
    worked.map_err(|_| "Vault stopped because of a mistake in it. What was saved is safe.".into())
}
