// SPDX-License-Identifier: GPL-3.0-only
//! The one-time codes: which of their pages is open, and what it shows. Their lock,
//! their keys and every rule about them are in Vault itself.

use crate::desk;
use crate::export;
use crate::picture;
use crate::places;
use crate::window::{App, At, Code, CodesPage, Line, LoginFor, Page, Place, Row, State, model};
use goreecloud_vault_app::codes::{Function, Typed};
use goreecloud_vault_app::vault::{
    self, Ask, CodeAsk, CodeRow, CodesLock, Secret, Tone, View, Waiting,
};
use goreecloud_vault_records::kinds::Kind;
use slint::{ComponentHandle, Global, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::time::{SystemTime, UNIX_EPOCH};
use zeroize::Zeroizing;

/// So many logins are offered at once. Typing a part of a name finds the others.
const OFFERED: usize = 4;
const FOUND: usize = 6;

/// Where somebody is, as far as Vault itself does not know it.
#[derive(Clone, Copy, Default, Eq, PartialEq)]
enum Step {
    #[default]
    List,
    Add,
    Type,
    Edit,
}

#[derive(Default)]
struct Pane {
    /// Gone once the window is closed, so that the vault can end too.
    asks: Option<Sender<Ask>>,
    codes: vault::Codes,
    step: Step,
    /// What the form was filled for. What was typed since is still right.
    subject: String,
    /// The login that is chosen, or none. `None` while nobody chose.
    login: Option<Option<u32>>,
    near: String,
    /// The login from which somebody came to open the codes.
    came_from: Option<u32>,
    /// What is picked on a list, and whether it has a code.
    picked: Option<(u32, bool)>,
    /// Each time that somebody goes elsewhere, so that a picture that comes late is
    /// not read into another page.
    turn: u64,
}

thread_local! {
    /// The window is used by one thread only.
    static PANE: RefCell<Pane> = RefCell::default();
}

fn with<T>(act: impl FnOnce(&mut Pane) -> T) -> T {
    PANE.with_borrow_mut(act)
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |time| time.as_secs())
}

/// In groups, because nobody keeps six digits in mind at once.
fn apart(code: &str) -> String {
    let middle = if code.len() == 8 { 4 } else { 3 };
    match code.split_at_checked(middle) {
        Some((first, rest)) if !rest.is_empty() => format!("{first} {rest}"),
        _ => code.into(),
    }
}

fn named(row: &CodeRow) -> String {
    match row.account.is_empty() {
        true => row.service.clone(),
        false => format!("{}, {}", row.service, row.account),
    }
}

/// What this code is at that time. Vault looks once a second, so for a moment the
/// next one can count already.
fn code(row: &CodeRow, time: u64) -> Code {
    let lasts = u64::from(row.seconds).max(1);
    let next_until = row.until.saturating_add(lasts);
    // The view only holds two intervals; a clock change or a suspended
    // desktop can put the current time outside both of them.
    let (text, next, until): (&str, Option<&str>, u64) =
        if time < row.until.saturating_sub(lasts) || time >= next_until {
            ("", None, time)
        } else if time < row.until {
            (&row.now, Some(&row.next), row.until)
        } else {
            (&row.next, None, next_until)
        };
    let left = until.saturating_sub(time).min(lasts);
    let digits: Vec<_> = text.chars().map(String::from).collect();
    let letter = row.service.trim().chars().next();
    Code {
        id: row.id as i32,
        service: (&row.service).into(),
        account: (&row.account).into(),
        name: named(row).into(),
        letter: letter.map_or_else(SharedString::default, |c| {
            c.to_uppercase().collect::<String>().into()
        }),
        now: apart(text).into(),
        next: next.map_or_else(SharedString::default, |next| apart(next).into()),
        left: left as i32,
        part: left as f32 / lasts as f32,
        // One digit after the other. How long it lasts is said roughly: nobody
        // wants to hear it count.
        spoken: if text.is_empty() {
            "Waiting for the current code.".into()
        } else {
            slint::format!(
                "{}. About {} seconds left.",
                digits.join(" "),
                left.div_ceil(10) * 10
            )
        },
    }
}

/// Change only what is different. Otherwise whoever uses the keyboard would lose
/// their place on the page once a second.
fn refresh(shown: &ModelRc<Code>, codes: Vec<Code>) -> Option<ModelRc<Code>> {
    let same = shown.row_count() == codes.len()
        && shown.iter().zip(&codes).all(|(old, new)| old.id == new.id);
    if !same {
        return Some(ModelRc::from(Rc::new(VecModel::from(codes))));
    }
    for (at, code) in codes.into_iter().enumerate() {
        if shown.row_data(at).as_ref() != Some(&code) {
            shown.set_row_data(at, code);
        }
    }
    None
}

impl Pane {
    fn ask(&self, ask: CodeAsk) {
        self.send(Ask::Code(ask));
    }

    fn send(&self, ask: Ask) {
        if let Some(asks) = &self.asks {
            let _ = asks.send(ask); // the vault is gone only when the program ends
        }
    }

    fn page(&self) -> CodesPage {
        let codes = &self.codes;
        let adding = matches!(self.step, Step::Add | Step::Type);
        match codes.lock {
            CodesLock::None => CodesPage::None,
            CodesLock::Shut if codes.copies.is_empty() => CodesPage::Shut,
            CodesLock::Shut => CodesPage::Old,
            CodesLock::Missing if adding => CodesPage::Older,
            CodesLock::Missing => CodesPage::Empty,
            CodesLock::Open => match (&codes.managed, &codes.new, &codes.wrong, self.step) {
                (Some(managed), ..) if managed.removing => CodesPage::Remove,
                (Some(_), .., Step::Edit) => CodesPage::Edit,
                (Some(_), ..) => CodesPage::One,
                (_, Some(new), ..) if new.kept => CodesPage::Kept,
                (_, Some(_), ..) => CodesPage::Found,
                (.., Some(_), _) => CodesPage::Wrong,
                (.., Step::Add) => CodesPage::Add,
                (.., Step::Type) => CodesPage::Type,
                _ if codes.rows.is_empty() && codes.unreadable == 0 => CodesPage::Empty,
                _ => CodesPage::List,
            },
        }
    }

    /// While they are closed, nothing says how many there are.
    fn count(&self) -> usize {
        match self.codes.lock {
            CodesLock::Open => self.codes.rows.len() + self.codes.unreadable,
            _ => 0,
        }
    }

    /// The code that a page is about, and the logins that it could belong to.
    fn subject(&self) -> Option<(&CodeRow, &[vault::LoginFor])> {
        let managed = self.codes.managed.as_ref();
        let managed = managed.map(|managed| (&managed.row, &*managed.logins));
        let new = self.codes.new.as_ref();
        managed.or(new.map(|new| (&new.row, &*new.logins)))
    }

    /// Those that are offered now, and how many more there are.
    fn offered(&self) -> (Vec<&vault::LoginFor>, usize) {
        let Some((_, logins)) = self.subject() else {
            return (Vec::new(), 0);
        };
        let near = self.near.trim().to_lowercase();
        let chosen = self.login.flatten();
        let mut all: Vec<_> = logins
            .iter()
            .filter(|login| {
                near.is_empty()
                    || [&login.name, &login.user]
                        .iter()
                        .any(|text| text.to_lowercase().contains(&near))
            })
            .collect();
        // The one that is chosen stays in sight, and the rest as Vault sorted it.
        all.sort_by_key(|login| Some(login.id) != chosen || !near.is_empty());
        let most = if near.is_empty() { OFFERED } else { FOUND };
        let more = all.len().saturating_sub(most);
        all.truncate(most);
        (all, more)
    }

    /// Another code is in front of somebody, or none.
    fn begin(&mut self, app: &App) {
        let codes = &self.codes;
        let subject = match (&codes.managed, &codes.new) {
            (Some(managed), _) => managed.handle.clone(),
            (_, Some(new)) => format!("new {} {}", new.kept, named(&new.row)),
            _ => String::new(),
        };
        if subject == self.subject {
            return;
        }
        self.subject = subject;
        self.near.clear();
        self.login = match (&codes.managed, &codes.new) {
            // A link to something that is on no list has to be chosen again.
            (Some(managed), _) if managed.linked && managed.row.login.is_none() => None,
            (Some(managed), _) => Some(managed.row.login),
            (_, Some(new)) => {
                let fits = new.logins.first().filter(|login| login.fits);
                Some(fits.map(|login| login.id))
            }
            _ => None,
        };
        let state = State::get(app);
        state.set_find_login(SharedString::default());
        let row = self.subject().map(|(row, _)| row);
        state.set_code_service(row.map_or("", |row| &row.service).into());
        state.set_code_account(row.map_or("", |row| &row.account).into());
    }

    fn fill_logins(&self, state: &State) {
        let (offered, more) = self.offered();
        let chosen = self.login;
        state.set_code_logins(model(offered.into_iter().map(|login| LoginFor {
            id: login.id as i32,
            name: (&login.name).into(),
            user: (&login.user).into(),
            on: chosen == Some(Some(login.id)),
        })));
        state.set_code_alone(chosen == Some(None));
        state.set_code_chosen(chosen.is_some());
        state.set_code_logins_more(match more {
            0 => SharedString::default(),
            1 => "One more. Type a part of its name.".into(),
            more => slint::format!("{more} more. Type a part of the name."),
        });
    }

    /// What changes by itself, because time goes by.
    fn fill_codes(&self, state: &State) {
        let time = now();
        let all = self.codes.rows.iter().map(|row| code(row, time)).collect();
        if let Some(rows) = refresh(&state.get_codes(), all) {
            state.set_codes(rows);
        }
        let of_login = self.picked.map(|(id, _)| id);
        let mine = self.codes.rows.iter();
        let mine = mine.filter(|row| row.login.is_some() && row.login == of_login);
        if let Some(rows) = refresh(
            &state.get_login_codes(),
            mine.map(|row| code(row, time)).collect(),
        ) {
            state.set_login_codes(rows);
        }
        let one = self.subject().map(|(row, _)| code(row, time));
        state.set_code(one.unwrap_or_default());
    }

    fn fill(&mut self, app: &App) {
        self.begin(app);
        let state = &State::get(app);
        self.fill_codes(state);
        self.fill_logins(state);
        let codes = &self.codes;
        state.set_code_count(self.count() as i32);
        state.set_codes_more(match codes.unreadable {
            0 => SharedString::default(),
            1 => " One more is there, which this version of Vault cannot read.".into(),
            more => {
                slint::format!(" {more} more are there, which this version of Vault cannot read.")
            }
        });
        let shut = codes.lock == CodesLock::Shut;
        state.set_login_code_shut(shut && self.picked.is_some_and(|(_, has)| has));
        let (title, text) = codes
            .wrong
            .as_ref()
            .map_or(("", ""), |wrong| (wrong.title, wrong.text));
        state.set_code_wrong_title(title.into());
        state.set_code_wrong_text(text.into());
        state.set_code_copies(model(codes.copies.iter().map(|copy| Line {
            title: (&copy.title).into(),
            text: (&copy.text).into(),
        })));
        state.set_code_copy(codes.picked_copy as i32);
        let managed = codes.managed.as_ref();
        let id = managed.and_then(|managed| managed.row.login);
        let login = managed.and_then(|managed| {
            let mut logins = managed.logins.iter();
            logins.find(|login| Some(login.id) == id)
        });
        state.set_code_login_id(login.map_or(-1, |login| login.id as i32));
        state.set_code_login(match (login, managed) {
            (Some(login), _) => (&login.name).into(),
            (_, Some(managed)) if managed.linked => "Not on the lists".into(),
            _ => "No login".into(),
        });
        state.set_codes_page(self.page());
    }

    fn change_step(&mut self, step: Step, clear_typed: impl FnOnce()) {
        self.turn += 1;
        // Cancel must discard typed input now, not only when the form opens
        // again. Keep invalid input only while correcting the same form.
        if self.step == Step::Type || step == Step::Type {
            clear_typed();
        }
        self.step = step;
    }

    fn go(&mut self, app: &App, step: Step) {
        self.change_step(step, || forget_key(&State::get(app)));
        let codes = &self.codes;
        if codes.new.is_some() || codes.wrong.is_some() || codes.managed.is_some() {
            self.ask(CodeAsk::Leave); // the answer shows the page
        } else {
            self.stay(app);
        }
    }

    /// Another page about the same code, or none that Vault has to know.
    fn stay(&mut self, app: &App) {
        self.send(Ask::Touch);
        say(app, Tone::Plain, "");
        self.fill(app);
    }

    fn typed(state: &State) -> Typed {
        Typed {
            service: state.get_code_service().into(),
            account: state.get_code_account().into(),
            key: Zeroizing::new(state.get_code_key().into()),
            function: match state.get_code_function() {
                1 => Function::Sha256,
                2 => Function::Sha512,
                _ => Function::Sha1,
            },
            digits: u8::try_from(6 + state.get_code_digits()).ok(),
            seconds: Some(if state.get_code_seconds() == 1 {
                60
            } else {
                30
            }),
        }
    }
}

fn forget_key(state: &State) {
    state.set_code_service(SharedString::default());
    state.set_code_account(SharedString::default());
    state.set_code_key(SharedString::default());
    state.set_find_login(SharedString::default());
    state.set_code_digits(0);
    state.set_code_seconds(0);
    state.set_code_function(0);
}

fn say(app: &App, tone: Tone, text: &str) {
    let state = State::get(app);
    state.set_note(text.into());
    state.set_tone(desk::tone(tone));
}

/// `3 codes`.
fn many(count: usize) -> String {
    match count {
        1 => "1 code".into(),
        n => format!("{n} codes"),
    }
}

/// What goes on once the codes are open, as a button says it, why they have to be
/// open for that, and where somebody comes from.
fn first(waiting: Waiting) -> (String, String, &'static str) {
    match waiting {
        Waiting::Codes(count) => (
            format!("move {}", many(count)),
            match count {
                1 => "It goes behind the lock of your codes, with its login. The lock stays open until Vault locks.",
                _ => "They go behind the lock of your codes, each with its login. It stays open until Vault locks.",
            }
            .into(),
            "Codes",
        ),
        Waiting::File { things, codes, .. } => (
            format!("bring in {}", places::things(things)),
            match codes {
                1 => "The file has 1 one-time code. It goes behind a lock of its own. Nothing is stored until that is open.".into(),
                n => format!("The file has {n} one-time codes. They go behind a lock of their own. Nothing is stored until it is open."),
            },
            "What was found",
        ),
    }
}

/// Codes that lie covered beside the passwords, and what became of them.
fn moving(app: &App, view: &View) {
    let state = State::get(app);
    if let Some(codes) = &view.codes_in {
        state.set_moving_codes(model(codes.moving.iter().map(|line| Row {
            name: (&line.title).into(),
            user: (&line.text).into(),
            letter: desk::letter(&line.title),
            ..Row::default()
        })));
        state.set_other_codes(model(codes.different.iter().map(|line| Line {
            title: (&line.title).into(),
            text: (&line.text).into(),
        })));
        state.set_move_codes_text(match (codes.moving.len(), codes.doubles) {
            (0, 0) => SharedString::default(),
            (0, _) => "Remove the copies".into(),
            (count, _) => slint::format!("Move {}", many(count)),
        });
    }
    if let Some(waiting) = view.waiting {
        let (does, why, back) = first(waiting);
        state.set_first_does(does.into());
        state.set_first_why(why.into());
        state.set_first_back(back.into());
        state.set_first_older(view.codes.lock == CodesLock::Missing);
    }
    state.set_codes_moved_one(view.moved_codes == 1);
    state.set_codes_moved_title(match view.moved_codes {
        1 => "1 code is at TOTP now".into(),
        n => slint::format!("{n} codes are at TOTP now"),
    });
}

/// Something new came from the vault.
pub fn show(app: &App, view: &View) {
    moving(app, view);
    let picked = view.picked.as_ref().map(|(id, _)| *id);
    let back = with(|pane| {
        let was = pane.codes.lock;
        pane.codes.clone_from(&view.codes);
        let all = view.rows.iter().chain(view.hidden.iter().flatten());
        let has = |id| all.clone().any(|row| row.id == id && row.code);
        pane.picked = picked.map(|id| (id, has(id)));
        if view.place != vault::Place::Open {
            let asks = pane.asks.take();
            *pane = Pane {
                asks,
                turn: pane.turn + 1,
                ..Pane::default()
            };
            forget_key(&State::get(app));
        } else if pane.step == Step::Edit && pane.codes.managed.is_none() {
            pane.step = Step::List; // it is saved
        } else if pane.codes.new.is_some() {
            pane.step = Step::List;
            forget_key(&State::get(app));
        }
        pane.fill(app);
        let opened = was == CodesLock::Shut && pane.codes.lock == CodesLock::Open;
        pane.came_from.take_if(|_| opened)
    });
    if let Some(login) = back {
        desk::open(app, login);
    }
}

/// Only time went by. Nothing else on the page has to move.
pub fn tick(app: &App, codes: vault::Codes) {
    with(|pane| {
        if pane.codes.lock == codes.lock {
            pane.codes = codes;
            pane.fill_codes(&State::get(app));
        }
    });
}

/// Somebody goes to another place. Vault itself forgets what was not finished.
pub fn leave(app: &App) {
    with(|pane| {
        pane.turn += 1;
        pane.step = Step::List;
        pane.came_from = None;
        forget_key(&State::get(app));
    });
}

/// Another window came to the front. Nobody should come back to a question about
/// removing something, and answer it by mistake.
pub fn look_away() {
    with(|pane| {
        if let Some(managed) = pane
            .codes
            .managed
            .as_ref()
            .filter(|managed| managed.removing)
        {
            pane.ask(CodeAsk::CancelRemove(managed.handle.clone()));
        }
    });
}

/// The window is closed. The vault ends when nobody can ask it any more.
pub fn end() {
    with(|pane| *pane = Pane::default());
}

/// Look for a square code without keeping the window waiting.
fn search(app: &App, look: impl FnOnce() -> Option<Result<Secret, &'static str>> + Send + 'static) {
    let state = State::get(app);
    if state.get_choosing() || state.get_busy() {
        return;
    }
    state.set_choosing(true);
    say(app, Tone::Plain, "");
    let turn = with(|pane| {
        pane.send(Ask::Touch);
        pane.turn
    });
    let weak = app.as_weak();
    std::thread::spawn(move || {
        let found = look();
        let _ = weak.upgrade_in_event_loop(move |app| {
            let state = State::get(&app);
            state.set_choosing(false);
            // Meanwhile they can have gone elsewhere, or Vault locked itself.
            let there = with(|pane| pane.turn == turn && pane.page() == CodesPage::Add);
            if !there || state.get_place() != Place::Open || state.get_at() != At::Totp {
                return;
            }
            match found {
                Some(Ok(text)) => with(|pane| pane.ask(CodeAsk::Read(text))),
                Some(Err(why)) => say(&app, Tone::Bad, why),
                None => {}
            }
        });
    });
}

fn from_file(path: &Path) -> Result<Secret, &'static str> {
    let (_, file) = export::Export::open(path)?;
    let about = file
        .metadata()
        .map_err(|_| "Vault cannot open that file.")?;
    picture::read(file, about.len())
}

pub fn connect(app: &App, asks: &Sender<Ask>) {
    with(|pane| pane.asks = Some(asks.clone()));
    let state = State::get(app);
    macro_rules! on {
        ($on:ident, |$app:ident, $pane:ident $(, $arg:ident)*| $do:expr) => {{
            let weak = app.as_weak();
            state.$on(move |$($arg),*| {
                if let Some($app) = weak.upgrade() {
                    let $app = &$app;
                    with(|$pane| $do);
                }
            });
        }};
    }
    // Checking a passphrase or a key takes a moment.
    on!(on_open_codes, |app, pane, phrase| {
        State::get(app).set_busy(true);
        pane.ask(CodeAsk::Open(Secret::new(phrase.into())));
    });
    on!(on_make_codes, |app, pane, phrase, paper| {
        State::get(app).set_busy(true);
        pane.ask(CodeAsk::Make(
            Secret::new(phrase.into()),
            Secret::new(paper.into()),
        ));
    });
    on!(on_restore_codes, |app, pane| {
        State::get(app).set_busy(true);
        pane.ask(CodeAsk::Restore);
    });
    on!(on_pick_code_copy, |_app, pane, at| pane
        .ask(CodeAsk::PickCopy(at.max(0) as usize)));
    on!(on_list_codes, |app, pane| {
        // Something else waited for their lock. Vault knows where that was.
        match State::get(app).get_page() {
            Page::CodesFirst => pane.ask(CodeAsk::Leave),
            _ => pane.go(app, Step::List),
        }
    });
    on!(on_move_codes_in, |app, pane| {
        State::get(app).set_busy(true);
        pane.ask(CodeAsk::MoveIn);
    });
    on!(on_add_code, |app, pane| pane.go(app, Step::Add));
    on!(on_type_code, |app, pane| pane.go(app, Step::Type));
    on!(on_edit_code, |app, pane, on| {
        pane.subject.clear(); // what was typed before does not count
        pane.step = if on { Step::Edit } else { Step::List };
        pane.stay(app);
    });
    on!(on_read_typed, |app, pane| {
        pane.ask(CodeAsk::Type(Pane::typed(&State::get(app))));
    });
    on!(on_copy_code, |_app, pane, id| {
        pane.ask(CodeAsk::Copy(u32::try_from(id).ok()));
    });
    on!(on_manage_code, |app, pane, id| {
        if State::get(app).get_at() == At::Totp {
            pane.ask(CodeAsk::Manage(id as u32));
        }
    });
    on!(on_near_login, |app, pane, text| {
        pane.near = text.into();
        pane.send(Ask::Touch);
        pane.fill_logins(&State::get(app));
    });
    on!(on_choose_login, |app, pane, id| {
        pane.login = Some(u32::try_from(id).ok());
        pane.send(Ask::Touch);
        say(app, Tone::Plain, "");
        pane.fill_logins(&State::get(app));
    });
    on!(on_keep_code, |_app, pane| {
        let id = pane.codes.new.as_ref().and_then(|new| new.row.login);
        pane.ask(CodeAsk::Keep(pane.login.unwrap_or(id)));
    });
    on!(on_save_code, |app, pane| {
        let state = State::get(app);
        let handle = pane.codes.managed.as_ref().map(|one| one.handle.clone());
        match (handle, pane.login) {
            (Some(handle), Some(login)) => pane.ask(CodeAsk::Edit {
                handle,
                service: state.get_code_service().into(),
                account: state.get_code_account().into(),
                login,
            }),
            (Some(_), None) => say(app, Tone::Bad, "Choose a login, or No login."),
            (None, _) => {}
        }
    });
    on!(on_ask_removal, |_app, pane, on| {
        if let Some(managed) = &pane.codes.managed {
            let handle = managed.handle.clone();
            pane.ask(match on {
                true => CodeAsk::PrepareRemove(handle),
                false => CodeAsk::CancelRemove(handle),
            });
        }
    });
    on!(on_remove_code, |_app, pane| {
        if let Some(managed) = &pane.codes.managed {
            pane.ask(CodeAsk::Remove(managed.handle.clone()));
        }
    });
    // These also go to another place, which wants the pane itself.
    let weak = app.as_weak();
    state.on_show_login_code(move || {
        if let Some(app) = weak.upgrade() {
            let login = with(|pane| pane.picked.map(|(id, _)| id));
            desk::visit(&app, At::Totp);
            with(|pane| pane.came_from = login);
        }
    });
    // Both files get the new passphrase, so the codes have to be open first.
    let weak = app.as_weak();
    state.on_new_passphrase(move || {
        if let Some(app) = weak.upgrade() {
            if with(|pane| pane.codes.lock == CodesLock::Shut) {
                desk::visit(&app, At::Totp);
            }
            with(|pane| pane.send(Ask::NewPassphrase));
        }
    });
    let weak = app.as_weak();
    state.on_manage_from_login(move |id| {
        if let Some(app) = weak.upgrade() {
            desk::visit(&app, At::Totp);
            with(|pane| pane.ask(CodeAsk::Manage(id as u32)));
        }
    });
    let weak = app.as_weak();
    state.on_open_linked(move || {
        if let Some(app) = weak.upgrade()
            && let Ok(id) = u32::try_from(State::get(&app).get_code_login_id())
        {
            desk::open(&app, id);
        }
    });
    let weak = app.as_weak();
    state.on_keep_recovery_codes(move || {
        if let Some(app) = weak.upgrade() {
            desk::visit(&app, At::Types);
            desk::make(Kind::Codes);
        }
    });
    let weak = app.as_weak();
    state.on_choose_picture(move || {
        if let Some(app) = weak.upgrade() {
            search(&app, || match export::choose("Choose the picture") {
                Ok(None) => None,
                Ok(Some(path)) => Some(from_file(&path)),
                Err(_) => Some(Err(
                    "This desktop has no window for choosing a file. Copy the picture, or type the key.",
                )),
            });
        }
    });
    let weak = app.as_weak();
    state.on_paste_code(move || {
        if let Some(app) = weak.upgrade() {
            search(&app, || Some(picture::copied()));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use goreecloud_vault_app::vault::{Codes, ManagedCode, NewCode};

    fn row(name: &str) -> CodeRow {
        CodeRow {
            id: 3,
            service: name.into(),
            account: "ada".into(),
            now: Secret::new("123456".into()),
            next: Secret::new("654321".into()),
            until: 1_000,
            seconds: 30,
            login: None,
        }
    }

    fn open(codes: Codes) -> Pane {
        Pane {
            codes: Codes {
                lock: CodesLock::Open,
                ..codes
            },
            ..Pane::default()
        }
    }

    #[test]
    fn digits_stand_in_two_groups() {
        for (code, seen) in [
            ("123456", "123 456"),
            ("1234567", "123 4567"),
            ("12345678", "1234 5678"),
            ("", ""),
        ] {
            assert_eq!(apart(code), seen);
        }
    }

    #[test]
    fn the_next_code_counts_when_its_time_has_come() {
        let row = row("Mail");
        let at = |time| {
            let code = code(&row, time);
            (code.now.to_string(), code.next.to_string(), code.left)
        };
        assert_eq!(at(970), ("123 456".into(), "654 321".into(), 30));
        assert_eq!(at(999), ("123 456".into(), "654 321".into(), 1));
        // Vault has not looked yet. Nobody gets a code that is over.
        assert_eq!(at(1_000), ("654 321".into(), String::new(), 30));
        assert_eq!(at(1_029), ("654 321".into(), String::new(), 1));
        // No cached digits outside either interval, even after a clock jump.
        for time in [10, 969, 1_030, 10_000] {
            assert_eq!(at(time), (String::new(), String::new(), 0));
            assert_eq!(code(&row, time).spoken, "Waiting for the current code.");
        }
        let code = code(&row, 982);
        assert_eq!(code.spoken, "1 2 3 4 5 6. About 20 seconds left.");
        assert_eq!(code.name, "Mail, ada");
        assert!((code.part - 0.6).abs() < 0.001);
    }

    #[test]
    fn entering_or_cancelling_the_typed_form_discards_its_key() {
        use std::cell::Cell;
        let mut pane = Pane::default();
        let clears = Cell::new(0);
        let clear = || clears.set(clears.get() + 1);
        pane.change_step(Step::Add, clear);
        assert_eq!(clears.get(), 0);
        pane.change_step(Step::Type, clear);
        assert_eq!(clears.get(), 1);
        for target in [Step::Add, Step::List] {
            let typed = RefCell::new(String::from("synthetic key"));
            pane.change_step(target, || typed.borrow_mut().clear());
            assert!(typed.borrow().is_empty());
            pane.change_step(Step::Type, clear);
        }
    }

    #[test]
    fn each_state_of_the_codes_has_its_page() {
        let mut pane = Pane::default();
        assert!(pane.page() == CodesPage::None);
        pane.codes.lock = CodesLock::Shut;
        assert!(pane.page() == CodesPage::Shut);
        pane.codes.copies = vec![vault::Line::default()];
        assert!(pane.page() == CodesPage::Old);
        pane.codes = Codes {
            lock: CodesLock::Missing,
            ..Codes::default()
        };
        assert!(pane.page() == CodesPage::Empty);
        pane.step = Step::Add;
        assert!(pane.page() == CodesPage::Older);

        let mut pane = open(Codes::default());
        assert!(pane.page() == CodesPage::Empty);
        // What nobody can read is not nothing.
        pane.codes.unreadable = 1;
        assert!(pane.page() == CodesPage::List);
        pane.codes.rows = vec![row("Mail"), row("Bank")];
        assert_eq!(pane.count(), 3);
        pane.codes.lock = CodesLock::Shut;
        assert_eq!(pane.count(), 0);
        pane.codes.lock = CodesLock::Open;
        pane.step = Step::Type;
        assert!(pane.page() == CodesPage::Type);
        let new = |kept| {
            Some(NewCode {
                row: row("Mail"),
                kept,
                ..NewCode::default()
            })
        };
        pane.codes.new = new(false);
        assert!(pane.page() == CodesPage::Found);
        pane.codes.new = new(true);
        assert!(pane.page() == CodesPage::Kept);
        let managed = |removing| {
            Some(ManagedCode {
                removing,
                ..ManagedCode::default()
            })
        };
        pane.codes.managed = managed(false);
        assert!(pane.page() == CodesPage::One);
        pane.step = Step::Edit;
        assert!(pane.page() == CodesPage::Edit);
        // The question about removing it comes before everything else.
        pane.codes.managed = managed(true);
        assert!(pane.page() == CodesPage::Remove);
    }

    #[test]
    fn the_chosen_login_stays_in_sight_and_the_others_can_be_found() {
        let login = |id: u32, name: &str| vault::LoginFor {
            id,
            name: name.into(),
            user: format!("user{id}@mail.example"),
            fits: false,
        };
        let names = ["Bank", "Cinema", "Garden", "Library", "School", "Tickets"];
        let logins = names.iter().zip(0..).map(|(name, id)| login(id, name));
        let mut pane = open(Codes {
            new: Some(NewCode {
                row: row("Mail"),
                logins: logins.collect(),
                kept: false,
            }),
            ..Codes::default()
        });
        let seen = |pane: &Pane| {
            let (all, more) = pane.offered();
            let names: Vec<_> = all.iter().map(|login| login.name.clone()).collect();
            (names.join(" "), more)
        };
        assert_eq!(seen(&pane), ("Bank Cinema Garden Library".into(), 2));
        pane.login = Some(Some(5));
        assert_eq!(seen(&pane), ("Tickets Bank Cinema Garden".into(), 2));
        pane.near = " LIB".into();
        assert_eq!(seen(&pane), ("Library".into(), 0));
        pane.near = "user4@".into();
        assert_eq!(seen(&pane), ("School".into(), 0));
        pane.near = "nobody".into();
        assert_eq!(seen(&pane), (String::new(), 0));
    }
}
