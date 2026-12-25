// SPDX-License-Identifier: GPL-3.0-only
//! The open vaults, and who may do what with them.
//!
//! - A person may do everything in the terminal in which they opened the vault.
//!   To see a secret, they type the passphrase once more.
//! - An assistant may see what there is, add something new and use actions that
//!   a person allowed. For everything else it asks, and a person decides.

use crate::action::{Action, Ready, prepare};
use crate::project::Wanted;
use crate::store::{ACTION, Item, Kind, Store, field};
use crate::terminal::{Terminal, calm, plain};
use crate::users::{ME, Users};
use crate::wire::{Allowed, NewField, OpenVault, Reply, Request, Value, Waiting, Wish};
use crate::{Done, ssh};
use goreecloud_vault_app::moving::{Found, Moving};
use goreecloud_vault_app::vault::{Clock, Secret};
use goreecloud_vault_passwords::{Kinds, generate};
use goreecloud_vault_records::Field;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::Weak;

/// Seconds after which nobody is asked any more.
const PATIENCE: u64 = 600;
const MOST_WISHES: usize = 20;
const MOST_HISTORY: usize = 500;

/// Who asks. The connection says so, and not the message.
#[derive(Clone, Debug)]
pub enum Who {
    Person(Option<Terminal>),
    Assistant { name: String, connection: u64 },
}

struct Opened {
    store: Store,
    terminals: BTreeSet<Terminal>,
    /// When a person last used it. Assistants do not count.
    used: u64,
    minutes: u64,
    running: Vec<Weak<crate::action::Running>>,
    /// Read from an export, while a person decides about it, and since when.
    moving: Option<(u64, Moving)>,
}

enum State {
    Waiting,
    Decided(Reply),
}

struct Asked {
    user: String,
    wish: Wish,
    reason: String,
    assistant: String,
    connection: u64,
    at: u64,
    state: State,
}

pub struct Keeper {
    users: Users,
    /// In memory only, and for this user only.
    runtime: PathBuf,
    clock: Clock,
    open: BTreeMap<String, Opened>,
    asked: BTreeMap<u32, Asked>,
    history: VecDeque<String>,
}

fn done(text: impl Into<String>) -> Reply {
    Reply::Done { text: text.into() }
}

fn things(count: usize) -> String {
    match count {
        1 => "1 thing".into(),
        count => format!("{count} things"),
    }
}

/// What an export has, for a person to read in a terminal.
fn described(found: &Found) -> String {
    let mut lines = vec![format!("From {}: {}", found.from, things(found.all))];
    let kinds = found.kinds.iter();
    lines.extend(kinds.map(|(kind, count)| format!("{count:>6}  {}", kind.facts().name)));
    for note in &found.notes {
        lines.push(format!("\n{}\n  {}", calm(&note.title), calm(&note.text)));
    }
    if !found.folders.is_empty() {
        lines.push(format!("\nFolders: {}", calm(&found.folders.join(", "))));
    }
    lines.join("\n")
}

fn with(text: String, doubts: &[String]) -> String {
    [&[text], doubts].concat().join("\n")
}

/// An assistant does not learn anything about a person or their money, only that
/// there is something, and which fields it has.
fn told(who: &Who, mut items: Vec<Item>) -> Vec<Item> {
    if let Who::Assistant { .. } = who {
        let personal = items.iter_mut().filter(|item| item.kind.facts().personal);
        for field in personal.flat_map(|item| &mut item.fields) {
            field.text = None;
            field.ending = None;
        }
    }
    items
}

fn made(value: Value) -> Done<Secret> {
    let kinds = |symbols| Kinds {
        symbols,
        ..Kinds::ALL
    };
    let made = match value {
        Value::Given(text) => return Ok(text),
        Value::Password { length, symbols } => generate(length, kinds(symbols)),
        // As hard to guess as a key of 256 bits, and safe in every file.
        Value::Token => generate(44, kinds(false)),
    };
    made.map_err(|_| "There is no randomness to be had now.".into())
}

fn finished(new: NewField) -> Done<Field> {
    Ok(Field {
        text: made(new.value)?,
        label: new.label,
        secret: new.secret,
    })
}

impl Wish {
    fn text(&self) -> String {
        match self {
            Self::See { item, field: None } => format!("See the secret of {item}"),
            Self::See {
                item,
                field: Some(field),
            } => format!("See {item}.{field}"),
            Self::Set { item, new } => match new.value {
                Value::Given(_) => format!("Put something else into {item}.{}", new.label),
                _ => format!(
                    "Put something new, made by Vault, into {item}.{}",
                    new.label
                ),
            },
            Self::Remove { item } => format!("Remove {item} for good"),
            Self::AddUser { name } => format!("Add the user {name}"),
            Self::RemoveUser { name } => format!("Remove the user {name}"),
        }
    }
}

impl Keeper {
    pub fn new(users: Users, runtime: PathBuf, clock: Clock) -> Self {
        Self {
            users,
            runtime,
            clock,
            open: BTreeMap::new(),
            asked: BTreeMap::new(),
            history: VecDeque::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    /// Lock what nobody used for long enough. Programs that already run keep
    /// what they were given, because a server would otherwise stop.
    pub fn tick(&mut self) {
        let now = (self.clock)();
        // The clock can also have been set back. Then nobody knows how long it was.
        let old = |opened: &Opened| {
            let idle = now.checked_sub(opened.used).unwrap_or(u64::MAX);
            idle >= opened.minutes * 60
        };
        self.open.retain(|_, opened| !old(opened));
        for opened in self.open.values_mut() {
            let waits = |(at, _): &(u64, Moving)| now.saturating_sub(*at) < PATIENCE;
            opened.moving = opened.moving.take().filter(waits);
        }
        self.asked
            .retain(|_, asked| now.saturating_sub(asked.at) < PATIENCE);
    }

    fn note(&mut self, who: &Who, what: &str) {
        let now = (self.clock)();
        let who = match who {
            Who::Person(_) => "You",
            Who::Assistant { name, .. } => name,
        };
        let time = goreecloud_vault_app::when::minute(now, now);
        self.history.push_back(format!("{time}  {who}: {what}"));
        if self.history.len() > MOST_HISTORY {
            self.history.pop_front();
        }
    }

    fn opened(&mut self, user: &str) -> Done<&mut Opened> {
        self.open.get_mut(user).ok_or(match user {
            ME => "Your vault is locked. Open it with: gc-vault unlock".into(),
            user => format!(
                "The vault of {user} is locked. Open it with: gc-vault unlock --user {user}"
            ),
        })
    }

    /// The vault, for the person who opened it in this terminal.
    fn mine(&mut self, who: &Who, user: &str) -> Done<&mut Store> {
        let Who::Person(terminal) = who else {
            return Err("An assistant cannot do that. It can ask for it.".into());
        };
        let now = (self.clock)();
        let opened = self.opened(user)?;
        if !terminal.is_some_and(|terminal| opened.terminals.contains(&terminal)) {
            return Err(
                "The vault was opened in another terminal. To use it here too: gc-vault unlock"
                    .into(),
            );
        }
        opened.used = now;
        Ok(&mut opened.store)
    }

    /// The vault, for what an assistant may do as well.
    fn ours(&mut self, who: &Who, user: &str) -> Done<&mut Store> {
        match who {
            Who::Person(_) => self.mine(who, user),
            Who::Assistant { .. } => Ok(&mut self.opened(user)?.store),
        }
    }

    pub fn handle(&mut self, who: &Who, request: Request) -> Reply {
        self.tick();
        self.answer(who, request)
            .unwrap_or_else(|why| Reply::No { why })
    }

    /// An assistant is not told that something hidden exists.
    fn not_hidden(&mut self, who: &Who, request: &Request) -> Done<()> {
        let (user, item) = match request {
            Request::Look { user, item } => (user, item),
            Request::Ask { user, wish, .. } => match wish {
                Wish::See { item, .. } | Wish::Set { item, .. } | Wish::Remove { item } => {
                    (user, item)
                }
                Wish::AddUser { .. } | Wish::RemoveUser { .. } => return Ok(()),
            },
            _ => return Ok(()),
        };
        let hidden = matches!(who, Who::Assistant { .. }) && self.ours(who, user)?.is_hidden(item);
        match hidden {
            true => Err(format!("There is nothing called {item}.")),
            false => Ok(()),
        }
    }

    fn answer(&mut self, who: &Who, request: Request) -> Done<Reply> {
        self.not_hidden(who, &request)?;
        Ok(match request {
            Request::Status {} => self.status(who),
            Request::Unlock {
                user,
                phrase,
                minutes,
            } => return self.unlock(who, &user, &phrase, minutes),
            Request::Lock { user } => self.lock(who, user.as_deref()),
            Request::List { user } => Reply::Items {
                items: told(who, self.ours(who, &user)?.items()),
            },
            Request::Look { user, item } => Reply::Item {
                item: told(who, vec![self.ours(who, &user)?.look(&item)?]).remove(0),
            },
            Request::See {
                user,
                item,
                field,
                phrase,
            } => {
                let store = self.mine(who, &user)?;
                if !store.opens_with(&phrase) {
                    return Err("That passphrase does not open the vault.".into());
                }
                let text = store.get(&item, field.as_deref())?;
                self.note(who, &format!("saw {item}"));
                Reply::Secret { text }
            }
            Request::Add {
                user,
                kind,
                name,
                title,
                fields,
            } => return self.add(who, &user, kind, &name, &title, fields),
            Request::Set { user, item, new } => {
                let label = new.label.clone();
                let new = finished(new)?;
                let store = self.mine(who, &user)?;
                store.set(&item, &label, Some(new))?;
                let doubts = store.doubts(&item);
                self.note(who, &format!("changed {item}.{label}"));
                done(with(format!("{item}.{label} is saved."), &doubts))
            }
            Request::Unset { user, item, field } => {
                self.mine(who, &user)?.set(&item, &field, None)?;
                self.note(who, &format!("removed {item}.{field}"));
                done(format!("{item}.{field} is gone."))
            }
            Request::Rename { user, item, title } => {
                self.mine(who, &user)?.rename(&item, &title)?;
                done("The title is saved.")
            }
            Request::Name { user, title, name } => {
                self.mine(who, &user)?.name(&title, &name)?;
                done(format!("{title} can now be called {name}."))
            }
            Request::Remove { user, item } => {
                self.mine(who, &user)?.remove(&item)?;
                self.note(who, &format!("removed {item}"));
                done(format!(
                    "{item} is gone. Backups that were made before still have it."
                ))
            }
            Request::LookInto { user, path } => {
                let moving = self.mine(who, &user)?.look_into(&path)?;
                let found = moving.found();
                let now = (self.clock)();
                self.opened(&user)?.moving = Some((now, moving));
                Reply::Found {
                    text: described(&found),
                    new: found.new,
                }
            }
            Request::BringIn { user, folders } => {
                self.mine(who, &user)?;
                let opened = self.opened(&user)?;
                let (_, moving) = opened.moving.take().ok_or(
                    "Vault no longer has what it read. Nothing was stored. Start again with: gc-vault import FILE",
                )?;
                let count = things(opened.store.bring_in(&moving, folders)?);
                self.note(who, &format!("moved in {count}"));
                done(format!("Now in your vault: {count}."))
            }
            Request::Forget { user } => {
                self.mine(who, &user)?;
                self.opened(&user)?.moving = None;
                done("Nothing was stored.")
            }
            Request::Allow { user, name, action } => {
                let text = serde_json::to_string(&action).map_err(|e| e.to_string())?;
                // Try it now: what does not work would only annoy an assistant.
                let ready = self.ready(who, &user, &action.plan)?;
                ready.running.end();
                let fields = vec![field(ACTION, &text, true)];
                let store = self.mine(who, &user)?;
                store.put(Kind::Other, &name, &format!("Action {name}"), fields)?;
                self.note(who, &format!("allowed the action {name}"));
                done(format!("Assistants may now use the action {name}."))
            }
            Request::Actions { user } => Reply::Actions {
                actions: self.actions(who, &user)?,
            },
            Request::Disallow { user, name } => {
                self.action(who, &user, &name)?;
                self.mine(who, &user)?.remove_action(&name)?;
                self.note(who, &format!("took back the action {name}"));
                done(format!("The action {name} is gone."))
            }
            Request::Ask { user, wish, reason } => return self.ask(who, user, wish, &reason),
            Request::Outcome { id } => return self.outcome(who, id),
            Request::Wishes {} => self.wishes(who)?,
            Request::Decide { id, yes, phrase } => return self.decide(who, id, yes, &phrase),
            Request::History {} => match who {
                Who::Person(_) => Reply::History {
                    lines: self.history.iter().cloned().collect(),
                },
                Who::Assistant { .. } => return Err("An assistant cannot see that.".into()),
            },
            // These are for the connection, and never come here.
            Request::Hello { .. } | Request::Run { .. } | Request::Perform { .. } => {
                return Err("Vault did not understand its own program.".into());
            }
        })
    }

    fn status(&self, who: &Who) -> Reply {
        let here = |opened: &Opened| match who {
            Who::Person(Some(terminal)) => opened.terminals.contains(terminal),
            _ => false,
        };
        let open = self.open.iter().map(|(user, opened)| OpenVault {
            user: user.clone(),
            minutes: opened.minutes,
            here: here(opened),
        });
        let waiting = |asked: &&Asked| matches!(asked.state, State::Waiting);
        Reply::Status {
            open: open.collect(),
            waiting: self.asked.values().filter(waiting).count(),
        }
    }

    fn unlock(&mut self, who: &Who, user: &str, phrase: &str, minutes: u64) -> Done<Reply> {
        let Who::Person(Some(terminal)) = who else {
            return Err("Only a person in a terminal can open a vault.".into());
        };
        let now = (self.clock)();
        let minutes = minutes.clamp(1, 480);
        let path = self.users.folder(user)?;
        match self.open.get_mut(user) {
            Some(opened) if !opened.store.opens_with(phrase) => {
                return Err("That passphrase does not open the vault.".into());
            }
            Some(opened) => {
                opened.terminals.insert(*terminal);
                (opened.used, opened.minutes) = (now, minutes);
            }
            None => {
                let store = Store::open(&path, user, phrase, self.clock.clone())?;
                let opened = Opened {
                    store,
                    terminals: BTreeSet::from([*terminal]),
                    used: now,
                    minutes,
                    running: Vec::new(),
                    moving: None,
                };
                self.open.insert(user.into(), opened);
            }
        }
        self.note(who, &format!("opened the vault of {user}"));
        Ok(done(format!(
            "Open in this terminal. It locks after {minutes} minutes without use, or with: gc-vault lock"
        )))
    }

    /// Everybody may do this, because it takes nothing from anybody.
    fn lock(&mut self, who: &Who, user: Option<&str>) -> Reply {
        let wanted = |name: &str| user.is_none_or(|user| user == name);
        for (_, opened) in self.open.iter().filter(|(name, _)| wanted(name)) {
            for running in opened.running.iter().filter_map(Weak::upgrade) {
                running.end();
            }
        }
        let before = self.open.len();
        self.open.retain(|name, _| !wanted(name));
        self.asked.retain(|_, asked| !wanted(&asked.user));
        if self.open.len() == before {
            return done("It was not open.");
        }
        self.note(who, "locked");
        done("Locked.")
    }

    fn add(
        &mut self,
        who: &Who,
        user: &str,
        kind: Kind,
        name: &str,
        title: &str,
        fields: Vec<NewField>,
    ) -> Done<Reply> {
        // First, so that nothing is made for nobody.
        self.ours(who, user)?;
        let mut fields: Vec<Field> = fields.into_iter().map(finished).collect::<Done<_>>()?;
        let mut told = String::new();
        if kind == Kind::SshKey {
            let at = fields.iter().position(|field| field.label == "comment");
            let comment = at.map(|at| fields.remove(at).text);
            let comment = comment.map_or(name.to_owned(), |text| text.to_string());
            let (private, public) = ssh::make(&comment)?;
            told = format!("\n{public}");
            fields.push(field("public", &public, false));
            fields.push(Field {
                label: "private".into(),
                text: private,
                secret: true,
            });
        }
        let title = if title.is_empty() { name } else { title };
        let store = self.ours(who, user)?;
        store.add(kind, name, title, fields)?;
        let doubts = store.doubts(name);
        self.note(who, &format!("added the {} {name}", kind.called()));
        let saved = format!("The {} {name} is saved.{told}", kind.called());
        Ok(done(with(saved, &doubts)))
    }

    /// Everything for one program. Names without a user are of `user`.
    pub fn ready(&mut self, who: &Who, user: &str, plan: &crate::project::Plan) -> Done<Ready> {
        let runtime = self.runtime.clone();
        let ready = prepare(&runtime, plan, |wanted: &Wanted| {
            let user = wanted.user.as_deref().unwrap_or(user);
            let store = self.mine(who, user)?;
            store.get(&wanted.item, wanted.field.as_deref())
        })?;
        Ok(self.watched(user, ready))
    }

    fn watched(&mut self, user: &str, ready: Ready) -> Ready {
        if let Some(opened) = self.open.get_mut(user) {
            opened.running.retain(|running| running.strong_count() > 0);
            let running = std::sync::Arc::downgrade(&ready.running);
            opened.running.push(running);
        }
        ready
    }

    pub fn run(&mut self, who: &Who, user: &str, plan: &crate::project::Plan) -> Done<Ready> {
        self.tick();
        self.mine(who, user)?;
        let ready = self.ready(who, user, plan)?;
        self.note(who, &format!("gave a program: {}", plan.wants().join(", ")));
        Ok(ready)
    }

    fn action(&mut self, who: &Who, user: &str, name: &str) -> Done<Action> {
        let text = self.ours(who, user)?.action(name);
        let text = text.ok_or(format!("There is no action called {name}."))?;
        serde_json::from_str(&text).map_err(|_| {
            format!("The action {name} was made by another version of Vault. Allow it again.")
        })
    }

    fn actions(&mut self, who: &Who, user: &str) -> Done<Vec<Allowed>> {
        let names = self.ours(who, user)?.actions();
        let allowed = |name: String| {
            let action = self.action(who, user, &name).ok()?;
            Some(Allowed {
                name,
                about: action.about,
                text: action.program.join(" "),
            })
        };
        Ok(names.into_iter().filter_map(allowed).collect())
    }

    /// What an assistant starts. The person agreed when they allowed it.
    pub fn start(&mut self, who: &Who, user: &str, name: &str) -> Done<(Action, Ready)> {
        self.tick();
        let action = self.action(who, user, name)?;
        let runtime = self.runtime.clone();
        let ready = prepare(&runtime, &action.plan, |wanted| {
            let user = wanted.user.as_deref().unwrap_or(user);
            let store = &self.opened(user)?.store;
            store.get(&wanted.item, wanted.field.as_deref())
        })?;
        self.note(who, &format!("used the action {name}"));
        Ok((action, self.watched(user, ready)))
    }

    fn ask(&mut self, who: &Who, user: String, wish: Wish, reason: &str) -> Done<Reply> {
        let Who::Assistant { name, connection } = who else {
            return Err("A person does not have to ask.".into());
        };
        let store = &self.opened(&user)?.store;
        // Say at once what cannot work, and do not bother a person with it.
        match &wish {
            Wish::See { item, field } => drop(store.get(item, field.as_deref())?),
            Wish::Set { item, .. } | Wish::Remove { item } => drop(store.look(item)?),
            Wish::RemoveUser { name } => self.users.can_go(name)?,
            Wish::AddUser { name } => {
                self.users.folder(name)?;
                if self.users.list().contains(name) {
                    return Err(format!("There is a user called {name}."));
                }
            }
        }
        if self.asked.len() >= MOST_WISHES {
            return Err("Too many questions are waiting for a person.".into());
        }
        // Not to be guessed by another conversation of the same program.
        let mut id = [0; 4];
        getrandom::fill(&mut id).map_err(|_| "There is no randomness to be had now.")?;
        let id = u32::from_le_bytes(id);
        let asked = Asked {
            user,
            wish,
            reason: plain(reason),
            assistant: name.clone(),
            connection: *connection,
            at: (self.clock)(),
            state: State::Waiting,
        };
        self.note(who, &format!("asked: {}", asked.wish.text()));
        self.asked.insert(id, asked);
        Ok(Reply::Asked { id })
    }

    /// Only the one who asked gets an answer, and only once.
    fn outcome(&mut self, who: &Who, id: u32) -> Done<Reply> {
        let mine = |asked: &&mut Asked| matches!(who, Who::Assistant { connection, .. } if *connection == asked.connection);
        let asked = self.asked.get_mut(&id).filter(mine).ok_or(
            "There is no such question. After ten minutes without an answer, or when the vault locks, it is dropped.",
        )?;
        if matches!(asked.state, State::Waiting) {
            return Ok(Reply::Undecided {});
        }
        match self.asked.remove(&id).map(|asked| asked.state) {
            Some(State::Decided(reply)) => Ok(reply),
            _ => Err("There is no such question.".into()),
        }
    }

    fn wishes(&self, who: &Who) -> Done<Reply> {
        if matches!(who, Who::Assistant { .. }) {
            return Err("An assistant cannot see that.".into());
        }
        let waiting = self
            .asked
            .iter()
            .filter(|(_, asked)| matches!(asked.state, State::Waiting));
        let wishes = waiting.map(|(&id, asked)| Waiting {
            id,
            user: asked.user.clone(),
            text: asked.wish.text(),
            assistant: asked.assistant.clone(),
            reason: asked.reason.clone(),
            add_user: match &asked.wish {
                Wish::AddUser { name } => Some(name.clone()),
                _ => None,
            },
        });
        Ok(Reply::Wishes {
            wishes: wishes.collect(),
        })
    }

    /// From any terminal, but a yes needs the passphrase.
    fn decide(&mut self, who: &Who, id: u32, yes: bool, phrase: &str) -> Done<Reply> {
        if matches!(who, Who::Assistant { .. }) {
            return Err("An assistant cannot decide that.".into());
        }
        let gone = || "That question is no longer waiting.".to_owned();
        let asked = self.asked.get(&id).ok_or_else(gone)?;
        if !matches!(asked.state, State::Waiting) {
            return Err(gone());
        }
        let user = asked.user.clone();
        if yes && !self.opened(&user)?.store.opens_with(phrase) {
            return Err("That passphrase does not open the vault.".into());
        }
        let mut asked = self.asked.remove(&id).ok_or_else(gone)?;
        let text = asked.wish.text();
        let answer = match yes {
            true => "agreed",
            false => "said no",
        };
        self.note(who, &format!("{answer}: {text}"));
        let reply = match yes {
            true => self.fulfill(&user, asked.wish),
            false => Err("The person said no.".into()),
        };
        let told = match &reply {
            Err(why) if yes => return Err(why.clone()),
            _ if yes => done("Agreed."),
            _ => done("Nothing was done."),
        };
        asked.wish = Wish::Remove {
            item: String::new(), // it could hold a secret, and is no longer needed
        };
        asked.state = State::Decided(reply.unwrap_or_else(|why| Reply::No { why }));
        asked.at = (self.clock)();
        self.asked.insert(id, asked);
        Ok(told)
    }

    fn fulfill(&mut self, user: &str, wish: Wish) -> Done<Reply> {
        let now = (self.clock)();
        let store = &mut self.opened(user)?.store;
        Ok(match wish {
            Wish::See { item, field } => Reply::Secret {
                text: store.get(&item, field.as_deref())?,
            },
            Wish::Set { item, new } => {
                let label = new.label.clone();
                store.set(&item, &label, Some(finished(new)?))?;
                done(format!("{item}.{label} is saved."))
            }
            Wish::Remove { item } => {
                store.remove(&item)?;
                done(format!("{item} is gone."))
            }
            // The person did it before they said yes.
            Wish::AddUser { name } => match self.users.list().contains(&name) {
                true => done(format!("{name} is a user now.")),
                false => return Err(format!("{name} was not set up.")),
            },
            Wish::RemoveUser { name } => {
                self.users.can_go(&name)?;
                self.lock(&Who::Person(None), Some(&name));
                self.users.remove(&name, now)?;
                done(format!("{name} is no longer a user. The vault was kept."))
            }
        })
    }
}

impl Store {
    /// The names of what assistants may do.
    pub(crate) fn actions(&self) -> Vec<String> {
        let named = self.everything().into_iter().filter(|item: &Item| {
            let mut labels = item.fields.iter().map(|field| &*field.label);
            item.kind == Kind::Other && labels.any(|label| label == ACTION)
        });
        named.filter_map(|item| item.name).collect()
    }
}
