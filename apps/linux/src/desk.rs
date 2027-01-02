// SPDX-License-Identifier: GPL-3.0-only
//! Where somebody is in an open vault: the places of the sidebar, the search and
//! what is open in front of them. Vault is asked for everything that it decides.

use crate::codes;
use crate::export::{self, Export};
use crate::places::{self, KINDS, Narrow, ONLY, Place as Listed, SINCE};
use crate::window::{
    Amount, App, Aside, At, Blank, Cell, Extra, Folder, Glance, Guide, Line, Menu, Offer, Page,
    Part, Picked, Place, Row, Sort, State, cells, model,
};
use goreecloud_vault_app::vault::{self, Ask, LookAt, Note, Own, Recipe, Secret, Tone, View};
use goreecloud_vault_passwords::Kinds;
use goreecloud_vault_records::kinds::{Form, Kind};
use slint::{ComponentHandle, Global, Image, Rgb8Pixel, SharedPixelBuffer, SharedString};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::{SystemTime, UNIX_EPOCH};

/// So many kinds are offered at once. The page with all of them has the rest.
const OFFERED: usize = 6;
/// A secret that is longer does not fit in large letters.
const LARGE: usize = 60;

#[derive(Default)]
struct Desk {
    /// Gone once the window is closed, so that the vault can end too.
    asks: Option<Sender<Ask>>,
    at: At,
    listed: Listed,
    /// The one that is open on the page with the folders.
    folder: Option<u32>,
    narrow: Narrow,
    query: String,
    near: String,
    rows: Vec<vault::Row>,
    hidden: Option<Vec<vault::Row>>,
    folders: Vec<(u32, String)>,
    looks: Vec<vault::Look>,
    picked: Option<u32>,
    /// The field that is most likely wanted, of something that is no login.
    main: Option<String>,
    /// What was typed into the form so far, by label.
    form: Vec<(String, Secret)>,
    /// The fields that a person added to the login whose form is open.
    own: Vec<Own>,
    form_number: u32,
    editing: bool,
    /// Asked for because it is the first on a list, and not here yet.
    asked: Option<u32>,
    /// What Vault said before that.
    said: Note,
    /// The file that somebody moves in from, until they go elsewhere.
    export: Option<Export>,
}

thread_local! {
    /// The window is used by one thread only.
    static DESK: RefCell<Desk> = RefCell::default();
}

fn with<T>(act: impl FnOnce(&mut Desk) -> T) -> T {
    DESK.with_borrow_mut(act)
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |time| time.as_secs())
}

pub fn tone(tone: Tone) -> i32 {
    match tone {
        Tone::Plain => 0,
        Tone::Good => 1,
        Tone::Bad => 2,
    }
}

pub fn letter(name: &str) -> SharedString {
    let first = name.trim().chars().next();
    first.map_or_else(SharedString::default, |c| {
        c.to_uppercase().collect::<String>().into()
    })
}

fn kind_number(kind: Option<Kind>) -> i32 {
    places::index(kind).map_or(-1, |at| at as i32)
}

fn row(row: &vault::Row) -> Row {
    Row {
        id: row.id as i32,
        name: (&row.name).into(),
        user: (&row.user).into(),
        kind: kind_number(row.kind),
        letter: letter(&row.name),
    }
}

impl Desk {
    fn ask(&self, ask: Ask) {
        if let Some(asks) = &self.asks {
            let _ = asks.send(ask); // the vault is gone only when the program ends
        }
    }

    fn list(&self) -> Vec<&vault::Row> {
        let hidden = self.hidden.as_deref();
        self.listed
            .rows(&self.rows, hidden, &self.narrow, &self.near, now())
    }

    fn row(&self, id: u32) -> Option<&vault::Row> {
        let hidden = self.hidden.iter().flatten();
        self.rows.iter().chain(hidden).find(|row| row.id == id)
    }

    fn folder_name(&self, id: u32) -> &str {
        let mut folders = self.folders.iter();
        folders.find(|f| f.0 == id).map_or("", |f| &f.1)
    }

    fn title(&self) -> String {
        match self.listed {
            Listed::Logins => "Logins".into(),
            Listed::Favorites => "Favorites".into(),
            Listed::Hidden => "Hidden Items".into(),
            Listed::Folder(id) => self.folder_name(id).into(),
            Listed::Kind(kind) => {
                places::index(Some(kind)).map_or_else(String::new, |at| KINDS[at].2.into())
            }
            Listed::NoList | Listed::Search => String::new(),
        }
    }

    fn nothing(&self) -> &'static str {
        match self.listed {
            _ if !self.near.trim().is_empty() => "Nothing here matches what you typed.",
            Listed::Search => "Nothing in your vault matches your search.",
            Listed::Logins => "There are no logins yet. The plus button makes the first one.",
            Listed::Favorites => "Nothing is a favorite yet. Open something and choose the star.",
            Listed::Hidden => "Nothing is hidden. Open something and choose Hide.",
            Listed::Folder(_) => "Nothing is in this folder.",
            _ => "There is nothing of this kind yet.",
        }
    }

    /// Somewhere else. Whatever was open or searched for there is over.
    fn leave(&mut self, app: &App) {
        if !self.query.is_empty() {
            self.query.clear();
            self.ask(Ask::Search(String::new()));
        }
        self.near.clear();
        self.narrow = Narrow::default();
        self.asked = None;
        self.said = Note::default();
        self.export = None;
        let state = State::get(app);
        state.set_near_text(SharedString::default());
        state.set_search_text(SharedString::default());
        state.set_aside(Aside::None);
        state.set_menu(Menu::None);
        codes::leave(app);
    }

    fn open_backups(&mut self, app: &App) {
        self.visit(app, At::Settings);
        State::get(app).set_part(1);
        self.ask(Ask::Go(vault::Page::Backups));
    }

    fn visit(&mut self, app: &App, at: At) {
        self.leave(app);
        self.at = at;
        self.listed = match at {
            At::Logins => Listed::Logins,
            At::Favorites => Listed::Favorites,
            At::Hidden => Listed::Hidden,
            At::Search => Listed::Search,
            _ => Listed::NoList,
        };
        self.ask(Ask::Go(match at {
            At::Settings => vault::Page::Settings,
            _ => vault::Page::Passwords,
        }));
        if at == At::Search {
            let state = State::get(app);
            state.set_searches(state.get_searches().wrapping_add(1));
        }
    }

    /// To the list that has this one.
    fn go_home(&mut self, app: &App, id: u32) {
        let Some(row) = self.row(id) else {
            return;
        };
        let home = Listed::home(row);
        self.leave(app);
        self.listed = home;
        self.at = match home {
            Listed::Logins => At::Logins,
            Listed::Search => At::Search,
            _ => At::Types,
        };
    }

    /// What can be chosen now: its name, whether it is chosen, and its drawing.
    fn offers(&self, menu: Menu) -> Vec<(String, bool, i32)> {
        match menu {
            Menu::None | Menu::Profile => Vec::new(),
            Menu::Add => {
                let kinds = KINDS[..OFFERED].iter().zip(0..);
                let mut all: Vec<_> = kinds
                    .map(|((_, one, _), at)| ((*one).to_owned(), false, at))
                    .collect();
                all.push(("Something else".into(), false, 20));
                all
            }
            Menu::Kind => self
                .kinds_here()
                .iter()
                .map(|&at| {
                    let (kind, _, many) = KINDS[at];
                    (many.into(), self.narrow.kind == Some(kind), -1)
                })
                .collect(),
            Menu::Folder => {
                let folders = self.folders.iter();
                folders
                    .map(|(id, name)| (name.clone(), self.narrow.folder == Some(*id), -1))
                    .collect()
            }
            Menu::Only => ONLY
                .map(|(only, name)| (name.into(), self.narrow.only == Some(only), -1))
                .into(),
            Menu::Since => SINCE
                .map(|(since, name)| (name.into(), self.narrow.since == Some(since), -1))
                .into(),
            Menu::Sort => {
                let row = self.picked.and_then(|id| self.row(id));
                let has = |id: &u32| row.is_some_and(|row| row.folders.contains(id));
                let folders = self.folders.iter();
                folders
                    .map(|(id, name)| (name.clone(), has(id), -1))
                    .collect()
            }
        }
    }

    /// Searching for a kind changes which there are, so the chosen one stays.
    fn kinds_here(&self) -> Vec<usize> {
        let there = |kind: Kind| {
            self.narrow.kind == Some(kind) || self.rows.iter().any(|row| row.kind == Some(kind))
        };
        (0..KINDS.len()).filter(|&at| there(KINDS[at].0)).collect()
    }

    /// Choose one of [`Desk::offers`]. Choosing it again takes it back.
    fn choose(&mut self, app: &App, menu: Menu, at: usize) {
        fn flip<T: PartialEq>(now: &mut Option<T>, to: Option<T>) {
            *now = if *now == to { None } else { to };
        }
        match menu {
            Menu::None | Menu::Profile => {}
            Menu::Add if at < OFFERED => {
                State::get(app).set_menu(Menu::None);
                self.make(KINDS[at].0);
            }
            Menu::Add => self.visit(app, At::Types),
            Menu::Kind => {
                let kind = self.kinds_here().get(at).map(|&at| KINDS[at].0);
                flip(&mut self.narrow.kind, kind);
            }
            Menu::Folder => {
                let folder = self.folders.get(at).map(|f| f.0);
                flip(&mut self.narrow.folder, folder);
            }
            Menu::Only => flip(&mut self.narrow.only, ONLY.get(at).map(|o| o.0)),
            Menu::Since => flip(&mut self.narrow.since, SINCE.get(at).map(|s| s.0)),
            Menu::Sort => {
                let on = self.offers(menu).get(at).is_some_and(|offer| offer.1);
                if let Some((folder, _)) = self.folders.get(at) {
                    self.ask(Ask::PutInto(*folder, !on));
                }
            }
        }
    }

    fn make(&self, kind: Kind) {
        self.ask(match kind {
            Kind::Password => Ask::Edit(false),
            kind => Ask::New(kind),
        });
    }

    /// Everything about lists and places. What is in them comes from `self` only, so
    /// that a locked vault leaves nothing behind.
    fn fill(&mut self, app: &App) {
        let state = State::get(app);
        let list = self.list();
        let ready = self
            .picked
            .is_some_and(|id| list.iter().any(|r| r.id == id));
        let first = list.first().map(|row| row.id);
        state.set_at(self.at);
        // The door of what is hidden is no list until somebody opened it.
        let shut = self.listed == Listed::Hidden && self.hidden.is_none();
        state.set_lists(self.listed != Listed::NoList && !shut);
        state.set_ready(ready);
        state.set_title(self.title().into());
        let deep = matches!(self.listed, Listed::Kind(_) | Listed::Folder(_));
        state.set_deep(deep);
        state.set_nothing(self.nothing().into());
        state.set_found(match self.listed {
            Listed::Search => places::things(list.len()).into(),
            _ => list.len().to_string().into(),
        });
        state.set_adds(match self.listed {
            Listed::Logins => "Add a login".into(),
            Listed::Kind(kind) => places::index(Some(kind))
                .map_or_else(SharedString::default, |at| {
                    slint::format!("Add: {}", KINDS[at].1)
                }),
            _ => SharedString::default(),
        });
        state.set_rows(model(list.into_iter().map(row)));
        let narrowed = [Menu::Kind, Menu::Folder, Menu::Only, Menu::Since].map(|menu| {
            let offers = self.offers(menu).into_iter();
            let mut on = offers.filter(|offer| offer.1);
            on.next()
                .map_or_else(SharedString::default, |offer| offer.0.into())
        });
        state.set_narrowed(model(narrowed));
        let menu = state.get_menu();
        let offers = self.offers(menu).into_iter();
        state.set_options(model(offers.map(|(text, on, icon)| Offer {
            text: text.into(),
            on,
            icon,
        })));
        if self.query.is_empty() {
            self.fill_all(app);
        }
        self.fill_folder(app);
        // Vault picks the first of everything. Here it has to be one of this list.
        let missing = first.filter(|_| state.get_lists() && !ready && !self.editing);
        if missing.is_some() && missing != self.asked {
            self.asked = missing;
            if let Some(id) = missing {
                self.ask(Ask::Pick(id));
            }
        }
    }

    /// What needs everything in the vault, and not only what a search found.
    fn fill_all(&self, app: &App) {
        let state = State::get(app);
        let favorites: Vec<_> = self.rows.iter().filter(|row| row.favorite).collect();
        state.set_favorite_count(favorites.len() as i32);
        state.set_favorites(model(favorites.into_iter().take(5).map(row)));
        let lately = places::lately(&self.rows, 3);
        let mut logins = lately.iter().filter(|row| row.kind == Some(Kind::Password));
        state.set_first_login(logins.next().map_or(-1, |row| row.id as i32));
        state.set_lately(model(lately.into_iter().map(row)));
        let total = self.rows.len();
        let (title, text, fine) = places::hero(&self.rows, total, &self.looks);
        state.set_hero_title(title.into());
        state.set_hero_text(text.into());
        state.set_fine(fine);
        state.set_looks(model(self.looks.iter().map(|look| Glance {
            title: (&look.title).into(),
            text: (&look.text).into(),
            what: match look.what {
                LookAt::Twice => 0,
                LookAt::Weak => 1,
                LookAt::Soon => 2,
                LookAt::Backup => 3,
                LookAt::Codes => 4,
            },
        })));
        state.set_kinds(model(KINDS.iter().map(|(kind, _, many)| Sort {
            name: (*many).into(),
            count: self.rows.iter().filter(|r| r.kind == Some(*kind)).count() as i32,
        })));
        state.set_folders(model(self.folders.iter().map(|(id, name)| Folder {
            id: *id as i32,
            name: name.into(),
            about: match self.inside(*id).count() {
                0 => "Empty".into(),
                n => places::things(n).into(),
            },
        })));
    }

    fn inside(&self, folder: u32) -> impl Iterator<Item = &vault::Row> {
        self.rows
            .iter()
            .filter(move |row| row.folders.contains(&folder))
    }

    fn fill_folder(&self, app: &App) {
        let state = State::get(app);
        let inside: Vec<_> = self
            .folder
            .iter()
            .flat_map(|id| self.inside(*id))
            .map(row)
            .collect();
        state.set_folder(self.folder.map_or(-1, |id| id as i32));
        let name = self.folder.map_or("", |id| self.folder_name(id));
        state.set_folder_name(name.into());
        state.set_folder_about(match inside.len() {
            0 => "Empty".into(),
            n => places::things(n).into(),
        });
        state.set_inside(model(inside));
    }

    /// The folder that was just made, or one that is still there.
    fn keep_folder(&mut self, folders: &[(u32, String)]) {
        let known = |id: u32| self.folders.iter().any(|f| f.0 == id);
        let mut new = folders.iter().filter(|f| !known(f.0));
        let made = new.next().filter(|_| !self.folders.is_empty());
        let still = self.folder.filter(|id| folders.iter().any(|f| f.0 == *id));
        let first = folders.first().map(|f| f.0);
        self.folder = made.map(|f| f.0).or(still).or(first);
    }
}

/// What is picked, with every field that can be shown.
fn picked(app: &App, desk: &mut Desk, view: &View) {
    let state = State::get(app);
    let nothing = vault::Picked::default();
    let (id, picked) = view
        .picked
        .as_ref()
        .map_or((None, &nothing), |(id, picked)| (Some(*id), picked));
    let row = id.and_then(|id| desk.row(id));
    let folders = row.map_or_else(Vec::new, |row| {
        let names = row.folders.iter().map(|id| desk.folder_name(*id));
        names.collect()
    });
    let keys: Vec<_> = picked.passkeys.iter().map(|key| &*key.name).collect();
    state.set_picked(Picked {
        name: (&picked.name).into(),
        user: (&picked.user).into(),
        site: (&picked.site).into(),
        note: (&picked.note).into(),
        changed: (&picked.changed).into(),
        kind: kind_number(picked.kind),
        letter: letter(&picked.name),
        login: picked.readable,
        known: picked.kind.is_some(),
        favorite: row.is_some_and(|row| row.favorite),
        hidden: picked.hidden,
        folders: folders.join(", ").into(),
        passkeys: keys.join(", ").into(),
    });
    let main = picked.kind.and_then(|kind| kind.facts().main);
    let main = picked
        .parts
        .iter()
        .find(|part| Some(&*part.label) == main && part.text.is_none());
    state.set_secret(match main {
        Some(part) => (&part.name).into(),
        None if picked.has_password => "Password".into(),
        None => SharedString::default(),
    });
    let shown = view.part.as_ref();
    let open = |label: &str| {
        shown
            .filter(|(shown, _)| shown == label)
            .map(|(_, text)| text)
    };
    let secret = match main {
        Some(part) => open(&part.label),
        None => view.password.as_ref(),
    };
    state.set_secret_shown(secret.is_some());
    state.set_password_shown(secret.is_some() || shown.is_some() || view.shared.is_some());
    let long = secret.filter(|s| s.chars().count() > LARGE || s.contains('\n'));
    state.set_long(long.map_or_else(SharedString::default, |text| text.as_str().into()));
    let short = secret.filter(|_| long.is_none());
    state.set_password(model(cells(short.map_or("", |text| text.as_str()))));
    let label = main.map(|part| part.label.clone());
    let parts = picked
        .parts
        .iter()
        .filter(|part| Some(&part.label) != label.as_ref());
    let part = |part: &vault::Part| {
        let read = open(&part.label);
        Part {
            label: (&part.label).into(),
            name: (&part.name).into(),
            text: match (&part.text, read, &part.ending) {
                (Some(text), ..) if text.is_empty() => "None".into(),
                (_, Some(text), _) if text.is_empty() => "None".into(),
                (Some(text), ..) => text.into(),
                (_, Some(text), _) => text.as_str().into(),
                (.., Some(end)) => slint::format!("Ends with {end}"),
                _ => "Covered".into(),
            },
            secret: part.text.is_none(),
            shown: read.is_some(),
        }
    };
    state.set_parts(model(parts.map(part)));
    state.set_own(model(picked.own.iter().map(part)));
    state.set_can_share(picked.kind == Some(Kind::Wifi));
    desk.main = label;
    desk.picked = id;
}

fn form(app: &App, desk: &mut Desk, view: &View) {
    let state = State::get(app);
    let open = view.page == vault::Page::Edit;
    let kind = view.form_kind.filter(|_| open);
    let name = places::index(kind).map_or("", |at| KINDS[at].1);
    state.set_form_kind(name.into());
    state.set_form_title(places::new(name).into());
    if !open {
        desk.form.clear();
        desk.own.clear();
        desk.form_number = 0;
        state.set_own_fields(model([]));
        state.set_own_at(-1);
        state.set_own_text(SharedString::default());
        state.set_blanks(model([]));
        return;
    }
    if desk.form_number == view.form {
        return; // what was typed since is still right
    }
    desk.form_number = view.form;
    desk.own.clone_from(&view.own);
    fill_own(&state, &desk.own);
    state.set_own_at(-1);
    state.set_own_back(false);
    state.set_make_length(20);
    state.set_make_letters(true);
    state.set_make_digits(true);
    state.set_make_symbols(true);
    let blanks = view.blanks.iter();
    desk.form = blanks
        .map(|blank| (blank.label.clone(), blank.text.clone()))
        .collect();
    fill_blanks(&state, view.blanks.iter().map(|blank| (blank, &blank.text)));
}

fn fill_own(state: &State, own: &[Own]) {
    state.set_own_fields(model(own.iter().map(|own| Extra {
        name: (&own.name).into(),
        text: own.text.as_str().into(),
        covered: own.covered,
        lines: own.text.contains('\n'),
    })));
}

fn fill_blanks<'a>(state: &State, blanks: impl Iterator<Item = (&'a vault::Blank, &'a Secret)>) {
    state.set_blanks(model(blanks.map(|(blank, text)| {
        let hint = match blank.form {
            Form::Date => ", such as 2027-04-30",
            Form::Month => ", such as 2027-04",
            _ => "",
        };
        let choices = match blank.form {
            Form::Choice(choices) => choices,
            _ => &[],
        };
        Blank {
            name: slint::format!("{}{hint}", blank.name),
            text: text.as_str().into(),
            form: match blank.form {
                Form::Lines => 1,
                Form::Choice(_) => 2,
                _ => 0,
            },
            secret: blank.secret,
            choices: model(choices.iter().map(|&choice| choice.into())),
        }
    })));
}

/// Letters as large as fit into the smallest window, and lines of the same length.
fn made(app: &App, view: &View) {
    let state = State::get(app);
    let Some(made) = &view.made else {
        state.set_made(model([]));
        state.set_made_text(SharedString::default());
        state.set_made_note(SharedString::default());
        return;
    };
    let count = made.text.chars().count();
    let words = matches!(made.recipe, Recipe::Phrase { .. } | Recipe::UserName);
    let (size, most) = match made.recipe {
        Recipe::SshKey => (17.0, 44),
        Recipe::Pin(_) => (56.0, 12),
        _ if count > 60 => (22.0, 34),
        _ if count > 20 => (29.0, 26),
        _ => (38.0, 20),
    };
    let lines = places::in_lines(&made.text, most, words);
    let plain = made.recipe == Recipe::SshKey;
    state.set_made(model(lines.iter().map(|line| {
        model(cells(line).map(|cell| Cell {
            kind: if plain { 0 } else { cell.kind },
            ..cell
        }))
    })));
    state.set_made_size(size);
    state.set_made_text(made.text.as_str().into());
    state.set_made_note((&made.note.text).into());
    state.set_made_tone(tone(made.note.tone));
}

/// A Wi-Fi for somebody else's camera.
fn shared(app: &App, view: &View) {
    let state = State::get(app);
    let shared = view.shared.as_ref();
    let network = shared.map_or("", |shared| &shared.network);
    state.set_share_network(network.into());
    let password = shared.and_then(|shared| shared.password.as_ref());
    state.set_share_open(password.is_none());
    state.set_share_password(model(cells(password.map_or("", |text| text.as_str()))));
    let code = shared.and_then(|shared| shared.code.as_ref());
    state.set_share_coded(code.is_some());
    state.set_share_code(code.map(picture).unwrap_or_default());
    state.set_share_side(code.map_or(1, |code| code.side as i32));
}

/// One point for each square. The window makes them larger, with sharp edges.
fn picture(code: &vault::Code) -> Image {
    let side = u32::try_from(code.side).unwrap_or_default();
    let ink = Rgb8Pixel::new(0x0D, 0x15, 0x30);
    let light = Rgb8Pixel::new(0xFF, 0xFF, 0xFF);
    let points = code
        .squares
        .iter()
        .map(|&dark| if dark == 1 { ink } else { light });
    let mut buffer = SharedPixelBuffer::new(side, side);
    for (point, color) in buffer.make_mut_slice().iter_mut().zip(points) {
        *point = color;
    }
    Image::from_rgb8(buffer)
}

/// What is in the export of another password manager, and what became of it.
fn moving(app: &App, desk: &Desk, view: &View) {
    let state = State::get(app);
    if let Some(found) = &view.found {
        state.set_found_from((&found.from).into());
        state.set_found_title(slint::format!("{} found", places::things(found.all)));
        state.set_found_new(found.new as i32);
        let mut kinds: Vec<_> = found
            .kinds
            .iter()
            .filter_map(|&(kind, count)| {
                let at = places::index(Some(kind))?;
                let (_, one, many) = KINDS[at];
                Some(Amount {
                    name: if count == 1 { one } else { many }.into(),
                    count: count as i32,
                    kind: at as i32,
                })
            })
            .collect();
        if found.codes > 0 {
            let last = found.kinds.last();
            let other = last.is_some_and(|(kind, _)| *kind == Kind::Other);
            let codes = Amount {
                name: if found.codes == 1 {
                    "One-time code"
                } else {
                    "One-time codes"
                }
                .into(),
                count: found.codes as i32,
                kind: -1,
            };
            kinds.insert(kinds.len() - usize::from(other), codes);
        }
        state.set_found_kinds(model(kinds));
        state.set_found_notes(model(found.notes.iter().map(|note| Line {
            title: (&note.title).into(),
            text: (&note.text).into(),
        })));
        state.set_found_folders(places::some(&found.folders).into());
    }
    state.set_moved_title(match view.moved {
        Some(1) => "1 thing is in your vault".into(),
        count => slint::format!("{} things are in your vault", count.unwrap_or_default()),
    });
    state.set_moved_codes(match view.moved_codes {
        0 => SharedString::default(),
        1 => "1 one-time code is at TOTP, behind its own lock.".into(),
        n => slint::format!("{n} one-time codes are at TOTP, behind their own lock."),
    });
    let export = desk.export.as_ref().map(Export::name);
    state.set_export_name(export.unwrap_or_default().into());
}

/// Something new came from the vault.
pub fn show(app: &App, view: &View) {
    let state = State::get(app);
    with(|desk| {
        if view.place != vault::Place::Open {
            // Everything else is forgotten here, too.
            let asks = desk.asks.take();
            *desk = Desk {
                asks,
                ..Desk::default()
            };
            state.set_menu(Menu::None);
            state.set_aside(Aside::None);
            state.set_part(0);
            state.set_near_text(SharedString::default());
            state.set_search_text(SharedString::default());
        }
        let said = std::mem::take(&mut desk.said);
        let note = match view.note.text.is_empty() && desk.asked.is_some() {
            true => said,
            false => view.note.clone(),
        };
        state.set_note((&note.text).into());
        state.set_tone(tone(note.tone));
        let edited = std::mem::replace(&mut desk.editing, view.page == vault::Page::Edit);
        desk.keep_folder(&view.folders);
        desk.rows.clone_from(&view.rows);
        desk.hidden.clone_from(&view.hidden);
        desk.folders.clone_from(&view.folders);
        desk.looks.clone_from(&view.looks);
        picked(app, desk, view);
        form(app, desk, view);
        made(app, view);
        shared(app, view);
        moving(app, desk, view);
        if edited && !desk.editing && view.note.tone == Tone::Good {
            // Vault forgot the search, so that what was saved is on its list.
            desk.query.clear();
            state.set_search_text(SharedString::default());
            let there = desk
                .picked
                .filter(|id| !desk.list().iter().any(|r| r.id == *id));
            if let Some(id) = there {
                desk.go_home(app, id);
            }
        }
        let asked = desk.asked;
        desk.fill(app);
        if desk.asked.is_some() && desk.asked != asked {
            desk.said = note;
        } else if desk.asked == asked && state.get_ready() {
            desk.asked = None;
        }
    });
}

/// Somebody chose a file, or did not. Meanwhile they can have gone elsewhere, or
/// Vault locked itself.
fn chosen(app: &App, path: Result<Option<PathBuf>, &'static str>) {
    let state = State::get(app);
    state.set_choosing(false);
    let there = state.get_place() == Place::Open
        && state.get_page() == Page::Settings
        && state.get_aside() == Aside::MoveIn;
    if !there {
        return;
    }
    let file = match path {
        Ok(None) => return,
        Ok(Some(path)) => Export::open(&path),
        Err(why) => Err(why),
    };
    match file {
        Ok((export, file)) => with(|desk| {
            state.set_busy(true);
            desk.export = Some(export);
            desk.ask(Ask::LookInto(Box::new(file)));
        }),
        Err(why) => {
            state.set_note(why.into());
            state.set_tone(tone(Tone::Bad));
        }
    }
}

/// The window is closed. The vault ends when nobody can ask it any more.
pub fn end() {
    with(|desk| *desk = Desk::default());
}

/// Go to one of the places, or to something in the vault, from the page of a code.
pub fn visit(app: &App, at: At) {
    with(|desk| desk.visit(app, at));
}

pub fn open(app: &App, id: u32) {
    with(|desk| {
        if desk.row(id).is_some() {
            desk.ask(Ask::Go(vault::Page::Passwords));
            desk.go_home(app, id);
            desk.ask(Ask::Pick(id));
        }
    });
}

pub fn make(kind: Kind) {
    with(|desk| desk.make(kind));
}

/// What is in front of the page changed, and Vault does not have to know.
fn refill(app: &App) {
    with(|desk| desk.fill(app));
    Guide::get(app).invoke_offer();
}

pub fn connect(app: &App, asks: &Sender<Ask>) {
    with(|desk| desk.asks = Some(asks.clone()));
    let state = State::get(app);
    /// Do something with the desk, and maybe with what was given.
    macro_rules! on {
        ($on:ident, |$app:ident, $desk:ident $(, $arg:ident)*| $do:expr) => {{
            let weak = app.as_weak();
            state.$on(move |$($arg),*| {
                if let Some($app) = weak.upgrade() {
                    let $app = &$app;
                    with(|$desk| $do);
                }
            });
        }};
    }
    on!(on_visit, |app, desk, at| desk.visit(app, at));
    on!(on_back, |app, desk| {
        let at = desk.at;
        desk.visit(app, at);
    });
    on!(on_open_kind, |app, desk, at| {
        match KINDS.get(at as usize) {
            Some((Kind::Password, ..)) => desk.visit(app, At::Logins),
            Some((kind, ..)) => {
                desk.visit(app, At::Types);
                desk.listed = Listed::Kind(*kind);
            }
            None => {}
        }
    });
    on!(on_open_folder, |app, desk, id| {
        desk.folder = Some(id as u32);
        desk.fill_folder(app);
    });
    on!(on_look, |app, desk, at| {
        let look = desk.looks.get(at as usize);
        let only = look.and_then(places::about);
        if only.is_some() {
            desk.visit(app, At::Search);
            desk.narrow.only = only;
        } else if look.is_some_and(|look| look.what == LookAt::Codes) {
            desk.ask(Ask::Go(vault::Page::CodesIn));
        } else {
            desk.open_backups(app);
        }
    });
    on!(on_open_backups, |app, desk| desk.open_backups(app));
    on!(on_open, |app, desk, id| {
        let id = id as u32;
        match desk.folder.filter(|_| desk.at == At::Folders) {
            Some(folder) => {
                desk.leave(app);
                desk.listed = Listed::Folder(folder);
            }
            None => desk.go_home(app, id),
        }
        desk.ask(Ask::Pick(id));
    });
    on!(on_copy_from, |_app, desk, id| desk
        .ask(Ask::CopyFrom(id as u32)));
    on!(on_search, |_app, desk, text| {
        desk.query = text.into();
        desk.ask(Ask::Search(desk.query.clone()));
    });
    on!(on_near, |app, desk, text| {
        desk.near = text.into();
        desk.fill(app);
    });
    on!(on_add_here, |_app, desk| match desk.listed {
        Listed::Logins => desk.make(Kind::Password),
        Listed::Kind(kind) => desk.make(kind),
        _ => {}
    });
    on!(on_show_password, |_app, desk, show| {
        desk.ask(match &desk.main {
            Some(label) => Ask::ShowPart(show.then(|| label.clone())),
            None => Ask::ShowPassword(show),
        });
    });
    on!(on_copy_password, |_app, desk| {
        desk.ask(match &desk.main {
            Some(label) => Ask::CopyPart(label.clone()),
            None => Ask::CopyPassword,
        });
    });
    on!(on_copy_user, |_app, desk| desk.ask(Ask::CopyUser));
    on!(on_copy_site, |_app, desk| desk.ask(Ask::CopySite));
    on!(on_show_part, |_app, desk, label, show| {
        desk.ask(Ask::ShowPart(show.then(|| label.into())));
    });
    on!(on_copy_part, |_app, desk, label| {
        desk.ask(Ask::CopyPart(label.into()));
    });
    on!(on_favorite, |_app, desk, on| desk.ask(Ask::Favorite(on)));
    on!(on_hide, |_app, desk, on| desk.ask(Ask::Hide(on)));
    on!(on_new_folder, |_app, desk, name| {
        desk.ask(Ask::NewFolder(name.into()));
    });
    on!(on_rename_folder, |_app, desk, name| {
        if let Some(folder) = desk.folder {
            desk.ask(Ask::RenameFolder(folder, name.into()));
        }
    });
    on!(on_remove_folder, |_app, desk| {
        if let Some(folder) = desk.folder {
            desk.ask(Ask::RemoveFolder(folder));
        }
    });
    on!(on_reveal, |app, desk, phrase| {
        State::get(app).set_busy(true); // checking it takes a moment
        desk.ask(Ask::Reveal(Secret::new(phrase.into())));
    });
    on!(on_save, |_app, desk, name, user, site, note| {
        let parts = [name, user, site, note].map(String::from);
        desk.ask(Ask::SaveWith(parts, desk.own.clone()));
    });
    on!(on_type_own, |_app, desk, at, text| {
        if let Some(own) = desk.own.get_mut(at as usize) {
            own.text = Secret::new(text.to_string());
        }
        desk.ask(Ask::Touch);
    });
    on!(on_open_own, |app, desk, at| {
        let state = State::get(app);
        // What was typed into the form is in the desk alone until now.
        fill_own(&state, &desk.own);
        let own = desk.own.get(at as usize);
        state.set_own_name(own.map_or_else(SharedString::default, |own| (&own.name).into()));
        state.set_own_text(SharedString::default());
        state.set_own_covered(own.is_some_and(|own| own.covered));
        state.set_own_wrong(SharedString::default());
        state.set_note(SharedString::default());
        state.set_own_at(at);
    });
    on!(on_close_own, |app, desk| close_own(app, &desk.own));
    on!(on_keep_own, |app, desk| {
        let state = State::get(app);
        let at = state.get_own_at() as usize;
        let name = state.get_own_name().trim().to_owned();
        let mut others = desk.own.iter().enumerate().filter(|(i, _)| *i != at);
        let twice = others.any(|(_, own)| own.name.to_lowercase() == name.to_lowercase());
        if name.is_empty() {
            state.set_own_wrong("Give the field a name first.".into());
        } else if twice {
            state.set_own_wrong(
                "This login has a field with this name already. Choose another one.".into(),
            );
        } else {
            let covered = state.get_own_covered();
            match desk.own.get_mut(at) {
                Some(own) => (own.name, own.covered) = (name, covered),
                None => desk.own.push(Own {
                    name,
                    text: Secret::new(state.get_own_text().into()),
                    covered,
                }),
            }
            close_own(app, &desk.own);
        }
    });
    on!(on_move_own, |app, desk, by| {
        let state = State::get(app);
        let at = state.get_own_at();
        let to = at + by;
        let moved = (0..desk.own.len() as i32).contains(&to);
        if moved {
            desk.own.swap(at as usize, to as usize);
            fill_own(&state, &desk.own);
            state.set_own_at(to);
        }
        state.set_tone(tone(Tone::Plain));
        state.set_note(match (moved, by < 0) {
            (true, true) => "Moved up.".into(),
            (true, false) => "Moved down.".into(),
            (false, true) => "It is the first one.".into(),
            (false, false) => "It is the last one.".into(),
        });
    });
    on!(on_drop_own, |app, desk| {
        let at = State::get(app).get_own_at() as usize;
        if at < desk.own.len() {
            desk.own.remove(at);
        }
        close_own(app, &desk.own);
    });
    on!(on_save_item, |_app, desk, name| {
        desk.ask(Ask::SaveItem(name.into(), desk.form.clone()));
    });
    let weak = app.as_weak();
    state.on_choose_file(move || {
        let Some(app) = weak.upgrade() else {
            return;
        };
        let state = State::get(&app);
        if state.get_choosing() || state.get_busy() {
            return;
        }
        state.set_choosing(true);
        state.set_note(SharedString::default());
        let weak = weak.clone();
        // It takes as long as somebody looks for the file.
        std::thread::spawn(move || {
            let path = export::choose("Choose the export");
            let _ = weak.upgrade_in_event_loop(move |app| chosen(&app, path));
        });
    });
    on!(on_delete_export, |app, desk| {
        let state = State::get(app);
        let deleted = desk.export.as_ref().map(Export::delete);
        let (tone, note) = match deleted {
            Some(Ok(())) => {
                desk.export = None;
                state.set_export_name(SharedString::default());
                (Tone::Good, "The file is deleted.")
            }
            Some(Err(why)) => (Tone::Bad, why),
            None => (Tone::Plain, ""),
        };
        state.set_note(note.into());
        state.set_tone(self::tone(tone));
        desk.ask(Ask::Touch);
    });
    on!(on_leave_form, |_app, desk| {
        desk.ask(Ask::Go(vault::Page::Passwords));
    });
    on!(on_open_aside, |app, desk, aside| {
        desk.visit(app, At::Settings);
        let state = State::get(app);
        state.set_part(1);
        state.set_aside(aside);
    });
    on!(on_generate, |_app,
                      desk,
                      at,
                      size,
                      letters,
                      digits,
                      symbols,
                      capitals,
                      number| {
        let kinds = Kinds {
            letters,
            digits,
            symbols,
        };
        let size = size.max(0) as usize;
        // In the order of `Generator` in `places.slint`.
        let recipe = match at {
            0 => Recipe::Password(size, kinds),
            1 => Recipe::Phrase {
                words: size,
                capitals,
                number,
            },
            2 => Recipe::Pin(size),
            3 => Recipe::UserName,
            4 => Recipe::Network,
            5 => Recipe::SshKey,
            _ => Recipe::Token,
        };
        desk.ask(Ask::Generate(recipe));
    });
    on!(on_copy_made, |_app, desk| desk.ask(Ask::CopyMade));
    on!(on_keep_made, |_app, desk| desk.ask(Ask::KeepMade));
    on!(on_type_blank, |app, desk, at, text| {
        let at = at as usize;
        if let Some((_, typed)) = desk.form.get_mut(at) {
            *typed = Secret::new(text.to_string());
        }
        // A choice shows what is chosen. A field already shows what was typed, and
        // writing it there again would move the cursor.
        let blanks = State::get(app).get_blanks();
        if let Some(blank) = slint::Model::row_data(&blanks, at).filter(|blank| blank.form == 2) {
            slint::Model::set_row_data(&blanks, at, Blank { text, ..blank });
        }
        desk.ask(Ask::Touch);
    });
    let weak = app.as_weak();
    state.on_open_menu(move |menu| {
        if let Some(app) = weak.upgrade() {
            State::get(&app).set_menu(menu);
            refill(&app);
        }
    });
    let weak = app.as_weak();
    state.on_option(move |at| {
        if let Some(app) = weak.upgrade() {
            let state = State::get(&app);
            let menu = state.get_menu();
            with(|desk| desk.choose(&app, menu, at as usize));
            // Something can be in several folders, so that menu stays.
            if menu != Menu::Sort {
                state.set_menu(Menu::None);
            }
            refill(&app);
        }
    });
}

/// Back to the form, with the fields as they are now.
fn close_own(app: &App, own: &[Own]) {
    let state = State::get(app);
    fill_own(&state, own);
    state.set_own_text(SharedString::default());
    state.set_note(SharedString::default());
    state.set_own_back(true);
    state.set_own_at(-1);
}

/// Whether a tip may stand on the page that is open now.
pub fn has_buttons(app: &App) -> bool {
    let state = State::get(app);
    let there = state.get_at() == At::Dashboard || state.get_lists() && state.get_ready();
    state.get_page() == Page::Passwords && state.get_menu() == Menu::None && there
}
