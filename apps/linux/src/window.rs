// SPDX-License-Identifier: GPL-3.0-only
//! Between the window and the vault: clicks go one way, the view comes back.

use crate::clipboard::Copier;
use goreecloud_vault_app::vault::{self, Ask, Capture, Effect, Setting, Tone, Vault, View};
use goreecloud_vault_passwords::Kinds;
use slint::winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent};
use slint::{ComponentHandle, Global, ModelRc, SharedString, VecModel};
use std::cell::Cell as Flag;
use std::rc::Rc;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;

slint::include_modules!();

fn model<T: Clone + 'static>(items: impl IntoIterator<Item = T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from_iter(items))
}

fn cells(text: Option<&vault::Secret>) -> ModelRc<Cell> {
    let text = text.map_or("", |text| text.as_str());
    model(text.chars().zip(1..).map(|(c, number)| Cell {
        ch: SharedString::from(c),
        number: slint::format!("{number}"),
        kind: match c {
            c if c.is_ascii_digit() => 1,
            c if !c.is_alphanumeric() => 2,
            _ => 0,
        },
    }))
}

fn lines(lines: &[vault::Line]) -> ModelRc<Line> {
    model(lines.iter().map(|line| Line {
        title: (&line.title).into(),
        text: (&line.text).into(),
    }))
}

/// In the order in which the window lists them.
const CAPTURES: [Capture; 3] = [Capture::Block, Capture::UntilLocked, Capture::Always];

/// `form` is the number of the form that the window shows already.
fn show(app: &App, view: &View, form: u32) {
    Theme::get(app).set_dark(view.dark);
    let state = State::get(app);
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
        // Moving in has no screens here yet, and nothing in this window asks for it.
        vault::Page::Found | vault::Page::Moved => Page::Settings,
        vault::Page::Screenshots => Page::Screenshots,
    });
    state.set_step(view.step.into());
    state.set_replacing(view.replacing);
    state.set_note((&view.note.text).into());
    state.set_tone(match view.note.tone {
        Tone::Plain => 0,
        Tone::Good => 1,
        Tone::Bad => 2,
    });
    state.set_groups(model(view.groups.iter().map(|group| group.as_str().into())));
    let picked = view.picked.as_ref();
    state.set_picked(picked.map_or_else(Picked::default, |(_, picked)| Picked {
        name: (&picked.name).into(),
        user: (&picked.user).into(),
        site: (&picked.site).into(),
        note: (&picked.note).into(),
        changed: (&picked.changed).into(),
        readable: picked.readable,
    }));
    state.set_picked_id(picked.map_or(-1, |(id, _)| *id as i32));
    state.set_total(view.total as i32);
    state.set_rows(model(view.rows.iter().map(|row| Row {
        id: row.id as i32,
        name: (&row.name).into(),
        user: (&row.user).into(),
        changed: (&row.changed).into(),
    })));
    state.set_password_shown(view.password.is_some());
    state.set_password(cells(view.password.as_ref()));
    state.set_fresh(cells(view.fresh.as_ref()));
    state.set_editing(view.editing);
    state.set_backups(lines(&view.backups));
    state.set_copies(lines(&view.copies));
    state.set_picked_copy(view.picked_copy as i32);
    state.set_lock_after(view.lock_after as i32);
    state.set_clear_after(view.clear_after as i32);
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
    on!(on_new_passphrase, send, Ask::NewPassphrase);
    on!(on_go, send, |page| Ask::Go(match page {
        Page::Passwords => vault::Page::Passwords,
        Page::Edit => vault::Page::Edit,
        Page::Backups => vault::Page::Backups,
        Page::Settings => vault::Page::Settings,
        Page::Screenshots => vault::Page::Screenshots,
    }));
    on!(on_search, send, |text| Ask::Search(text.into()));
    on!(on_pick, send, |id| Ask::Pick(id as u32));
    on!(on_show_password, send, |show| Ask::ShowPassword(show));
    on!(on_copy_password, send, Ask::CopyPassword);
    on!(on_copy_user, send, Ask::CopyUser);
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
    on!(on_back_up, send, Ask::BackUp);
    on!(on_pick_copy, send, |index| Ask::PickCopy(index as usize));
    on!(on_leave_closed, send, Ask::LeaveClosed);
    on!(on_change_lock_after, send, Ask::Setting(Setting::LockAfter));
    on!(
        on_change_clear_after,
        send,
        Ask::Setting(Setting::ClearAfter)
    );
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

/// Tell the window whether it is the one that somebody uses.
fn watch_front(app: &App) {
    let weak = app.as_weak();
    let front = Rc::new(Flag::new(true));
    app.window().on_winit_window_event(move |_, event| {
        if let WindowEvent::Focused(now) = *event {
            front.set(now);
            let set = |weak: &slint::Weak<App>, now| {
                if let Some(app) = weak.upgrade() {
                    State::get(&app).set_in_front(now);
                }
            };
            if now {
                let (weak, front) = (weak.clone(), front.clone());
                slint::Timer::single_shot(UNCOVER, move || set(&weak, front.get()));
            } else {
                set(&weak, false);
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

pub fn run(mut vault: Vault) -> Result<(), String> {
    let failed = |error: slint::PlatformError| format!("The window could not be opened: {error}");
    let app = App::new().map_err(failed)?;
    State::get(&app).set_version(env!("CARGO_PKG_VERSION").into());
    Theme::get(&app).set_mono(fixed_width());
    show(&app, vault.view(), 0);
    watch_front(&app);
    let (asks, asked) = channel();
    connect(&app, &asks);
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
            if let Effect::Copy(text, seconds) = vault.handle(ask) {
                copier.copy(text, seconds);
            }
            let view = vault.view().clone();
            if quiet && view.place == was {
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
    drop(app);
    let worked = worker.join();
    ended.map_err(failed)?;
    worked.map_err(|_| "Vault stopped because of a mistake in it. What was saved is safe.".into())
}
