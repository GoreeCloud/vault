// SPDX-License-Identifier: GPL-3.0-only
//! Vault with Keyring's real service and client over a real socket. The counter
//! behind the service is in memory, so that every answer can be brought about.
//! `tpm.rs` uses a simulated TPM. Made-up data only.

mod support;

use goreecloud_vault_chamber::anchor::{Anchor, AnchorError, Mark, Wear};
use goreecloud_vault_chamber::live::LiveError;
use goreecloud_vault_chamber::store::{StoreError, check, restore_backup, review_backup};
use goreecloud_vault_chamber::unlock::Unlock;
use goreecloud_vault_keyring_counter::{KeyringCounter, Trouble};
use keyring_core::generation::{CounterModel, Mark as Kept, StoreLabel};
use keyring_counter_service::client::{Client, NoAnswer};
use keyring_counter_service::server::{SOCKET, Server};
use keyring_counter_service::service::Policy;
use keyring_counter_service::wire::{ANSWER, Answer, REQUEST, Request};
use keyring_counter_service::{Counter, Fault};
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{JoinHandle, sleep, spawn};
use std::time::Duration;
use support::{Live, Scratch, add, chamber, create, key, me, open, ready, texts, why};

const PATIENCE: Duration = Duration::from_millis(400);

/// What goes wrong inside the counter.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Trick {
    #[default]
    None,
    Exhausted,
    /// The change could not be made. The service answers "later".
    NotDone,
    /// Unclear, and the change did not happen.
    UnclearBefore,
    /// Unclear, and the change happened.
    UnclearAfter,
    /// No answer to anything.
    Dead,
}

#[derive(Default)]
struct State {
    model: CounterModel,
    trick: Trick,
    wear: Option<(u64, bool)>,
    asked: usize,
}

/// Outlives the service, as a TPM would.
#[derive(Clone, Default)]
struct Memory(Arc<Mutex<State>>);

impl Memory {
    fn set(&self, trick: Trick) {
        self.0.lock().unwrap().trick = trick;
    }

    fn change(
        &self,
        act: impl FnOnce(&mut CounterModel) -> Result<(), Fault>,
    ) -> Result<(), Fault> {
        let state = &mut *self.0.lock().unwrap();
        state.asked += 1;
        match state.trick {
            Trick::None => act(&mut state.model),
            Trick::Exhausted => Err(Fault::Exhausted),
            Trick::NotDone => Err(Fault::NotDone),
            Trick::UnclearBefore | Trick::Dead => Err(Fault::Unavailable),
            Trick::UnclearAfter => act(&mut state.model).and(Err(Fault::Unavailable)),
        }
    }

    fn look<T>(&self, act: impl FnOnce(&mut State) -> Result<T, Fault>) -> Result<T, Fault> {
        let state = &mut *self.0.lock().unwrap();
        state.asked += 1;
        match state.trick {
            Trick::Dead => Err(Fault::Unavailable),
            _ => act(state),
        }
    }
}

impl Counter for Memory {
    fn read(&mut self, owner: u64, store: StoreLabel) -> Result<Kept, Fault> {
        self.look(|state| Counter::read(&mut state.model, owner, store))
    }

    fn register(&mut self, owner: u64, store: StoreLabel, first: Kept) -> Result<(), Fault> {
        self.change(|model| Counter::register(model, owner, store, first))
    }

    fn advance(
        &mut self,
        owner: u64,
        store: StoreLabel,
        current: Kept,
        next: Kept,
    ) -> Result<(), Fault> {
        self.change(|model| Counter::advance(model, owner, store, current, next))
    }

    fn stores(&mut self, owner: u64) -> Result<usize, Fault> {
        self.look(|state| Counter::stores(&mut state.model, owner))
    }

    fn wear(&mut self) -> Result<Option<(u64, bool)>, Fault> {
        self.look(|state| Ok(state.wear))
    }
}

/// Something that listens on a socket until it is dropped.
struct Listening {
    socket: PathBuf,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Listening {
    fn start(socket: PathBuf, mut serve_one: impl FnMut() + Send + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let ends = stop.clone();
        let serve = move || {
            while !ends.load(Ordering::SeqCst) {
                serve_one();
            }
        };
        Self {
            socket,
            stop,
            thread: Some(spawn(serve)),
        }
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        drop(UnixStream::connect(&self.socket)); // it waits for a caller
        let _ = self.thread.take().unwrap().join();
        let _ = std::fs::remove_file(&self.socket);
    }
}

fn policy() -> Policy {
    Policy::new([me()]).unwrap()
}

fn serve(folder: &Path, memory: &Memory, policy: Policy) -> Listening {
    let mut server = Server::start(folder, memory.clone(), policy).unwrap();
    Listening::start(folder.join(SOCKET), move || server.serve_one().unwrap())
}

fn counter(folder: &Path) -> KeyringCounter {
    KeyringCounter::new(folder, me()).with_patience(PATIENCE)
}

/// What goes wrong between Vault and the service.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Line {
    Fine,
    LosesTheRequest,
    LosesTheAnswer,
    CutsTheAnswer,
    GarblesTheAnswer,
    AnswersSomethingElse,
    IsTooLate,
}

/// Somebody in the middle who passes everything on, or not quite.
fn relay(front: &Path, back: &Path) -> (Listening, Arc<Mutex<Line>>) {
    let line = Arc::new(Mutex::new(Line::Fine));
    let (set, back) = (line.clone(), back.join(SOCKET));
    let listener = UnixListener::bind(front.join(SOCKET)).unwrap();
    let serve = move || {
        let (mut vault, _) = listener.accept().unwrap();
        let mut request = [0; REQUEST];
        if vault.read_exact(&mut request).is_err() {
            return;
        }
        let line = *line.lock().unwrap();
        if line == Line::LosesTheRequest {
            return;
        }
        let mut service = UnixStream::connect(&back).unwrap();
        service.write_all(&request).unwrap();
        let mut answer = [0; ANSWER];
        service.read_exact(&mut answer).unwrap();
        match line {
            Line::LosesTheAnswer => return,
            Line::GarblesTheAnswer => answer[20] ^= 1,
            Line::AnswersSomethingElse => answer = Answer::DoesNotWear.to_bytes(),
            Line::IsTooLate => sleep(PATIENCE + Duration::from_millis(200)),
            _ => {}
        }
        let sent = if line == Line::CutsTheAnswer {
            30
        } else {
            ANSWER
        };
        let _ = vault.write_all(&answer[..sent]);
    };
    (Listening::start(front.join(SOCKET), serve), set)
}

/// The same cases that Vault's rules and Keyring's counter run.
#[test]
fn the_service_follows_the_shared_contract() {
    let scratch = Scratch::new();
    let folder = scratch.folder("service");
    let mut generous = policy();
    generous.changes_at_once = 1_000;
    let _service = serve(&folder, &Memory::default(), generous);
    let mut counter = counter(&folder);
    let mark = |text: &str| {
        let (generation, save) = text.split_once(':').unwrap();
        Mark {
            generation: generation.parse().unwrap(),
            save: [save.parse().unwrap(); 24],
        }
    };
    let cases = include_str!("../../../core/chamber/tests/fixtures/counter-contract-v2.txt");
    let (mut store, mut checked) = ([0; 16], 0);
    for line in cases.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with("store ") {
            store[0] += 1;
            continue;
        }
        let (call, expected) = line.split_once(" => ").unwrap();
        let words: Vec<_> = call.split(' ').collect();
        let outcome = match words[0] {
            "read" => counter.read(&store).map(|found| match found {
                Some(m) => format!("{}:{}", m.generation, m.save[0]),
                None => "unknown".into(),
            }),
            "register" => {
                let done = counter.register(&store, mark(words[1]));
                done.map(|()| "ok".into())
            }
            _ => {
                let done = counter.advance(&store, mark(words[1]), mark(words[2]));
                done.map(|()| "ok".into())
            }
        };
        let shown = outcome.unwrap_or_else(|error| match error {
            AnchorError::Conflict => "conflict".into(),
            AnchorError::AlreadyRegistered => "exists".into(),
            AnchorError::Unknown => "unknown".into(),
            other => format!("{other:?}"),
        });
        assert_eq!(shown, expected, "{line}");
        checked += 1;
    }
    assert_eq!(checked, 33);
}

#[test]
fn a_chamber_lives_with_the_service_and_an_older_file_is_refused() {
    let scratch = Scratch::new();
    let folder = scratch.folder("service");
    let memory = Memory::default();
    let service = serve(&folder, &memory, policy());
    let file = scratch.file();
    let mut live = ready(create(&file, counter(&folder)));
    assert_eq!(add(&mut live, "one"), None);
    drop(live);
    let old = std::fs::read(&file).unwrap();
    let mut live = ready(open(&file, counter(&folder)));
    assert_eq!(add(&mut live, "two"), None);
    assert_eq!(live.mark().generation, 3);
    drop(live);

    // The service starts again and still knows.
    drop(service);
    assert_eq!(
        why(open(&file, counter(&folder))),
        StoreError::AnchorUnavailable
    );
    let _service = serve(&folder, &memory, policy());
    assert_eq!(texts(&ready(open(&file, counter(&folder)))), ["one", "two"]);
    let new = std::fs::read(&file).unwrap();
    std::fs::write(&file, old).unwrap();
    assert_eq!(why(open(&file, counter(&folder))), StoreError::Stale);
    std::fs::write(&file, new).unwrap();
    assert!(open(&file, counter(&folder)).is_ok());
}

/// The most important property. Whatever goes wrong while saving: what is said
/// to be saved is there afterwards, what is refused is not, and an unclear save
/// is complete or absent once the chamber is opened again.
#[test]
fn every_answer_about_a_save_is_true() {
    use StoreError::{Interrupted, LimitReached, TryLater};
    let tricks = [
        (Trick::None, Line::Fine, None, true),
        (Trick::Exhausted, Line::Fine, Some(LimitReached), false),
        (Trick::NotDone, Line::Fine, Some(TryLater), false),
        (Trick::UnclearBefore, Line::Fine, Some(Interrupted), false),
        (Trick::UnclearAfter, Line::Fine, Some(Interrupted), true),
        (Trick::Dead, Line::Fine, Some(Interrupted), false),
        (Trick::None, Line::LosesTheRequest, Some(Interrupted), false),
        (Trick::None, Line::LosesTheAnswer, Some(Interrupted), true),
        (Trick::None, Line::CutsTheAnswer, Some(Interrupted), true),
        (Trick::None, Line::GarblesTheAnswer, Some(Interrupted), true),
        (
            Trick::None,
            Line::AnswersSomethingElse,
            Some(Interrupted),
            true,
        ),
        (Trick::None, Line::IsTooLate, Some(Interrupted), true),
        // Certain that nothing changed, but Vault never hears of it.
        (
            Trick::Exhausted,
            Line::LosesTheAnswer,
            Some(Interrupted),
            false,
        ),
    ];
    for (trick, wire, expected, happened) in tricks {
        let case = format!("{trick:?}, {wire:?}");
        let scratch = Scratch::new();
        let (front, back) = (scratch.folder("front"), scratch.folder("back"));
        let memory = Memory::default();
        let _service = serve(&back, &memory, policy());
        let (_relay, line) = relay(&front, &back);
        let set = |trick, wire| {
            memory.set(trick);
            *line.lock().unwrap() = wire;
        };
        let file = scratch.file();
        let mut live = ready(create(&file, counter(&front)));
        assert_eq!(add(&mut live, "before"), None);

        set(trick, wire);
        let said = add(&mut live, "it");
        set(Trick::None, Line::Fine);
        assert_eq!(said, expected, "{case}");
        // What is shown is never ahead of what was confirmed.
        assert_eq!(
            texts(&live).contains(&"it".into()),
            said.is_none(),
            "{case}"
        );
        let unclear = said == Some(Interrupted);
        // After an unclear save this handle must not save again.
        let next = add(&mut live, "next");
        assert_eq!(next, unclear.then_some(Interrupted), "{case}");
        let held = if unclear { live.copy().err() } else { None };
        assert_eq!(held.is_some(), unclear, "{case}");
        drop(live);

        let mut live = ready(open(&file, counter(&front)));
        let mut there = vec!["before".to_string()];
        there.extend(happened.then(|| "it".into()));
        there.extend((!unclear).then(|| "next".into()));
        assert_eq!(texts(&live), there, "{case}");
        assert_eq!(add(&mut live, "zebra"), None, "it goes on, {case}");
    }
}

/// The same while a chamber is being made.
#[test]
fn every_answer_about_a_new_chamber_is_true() {
    use StoreError::{Interrupted, LimitReached, TryLater};
    for (trick, wire, expected, kept, known) in [
        (Trick::Exhausted, Line::Fine, LimitReached, false, false),
        (Trick::NotDone, Line::Fine, TryLater, false, false),
        (Trick::UnclearBefore, Line::Fine, Interrupted, true, false),
        (Trick::UnclearAfter, Line::Fine, Interrupted, true, true),
        (Trick::None, Line::LosesTheRequest, Interrupted, true, false),
        (Trick::None, Line::LosesTheAnswer, Interrupted, true, true),
        (
            Trick::None,
            Line::AnswersSomethingElse,
            Interrupted,
            true,
            true,
        ),
    ] {
        let scratch = Scratch::new();
        let (front, back) = (scratch.folder("front"), scratch.folder("back"));
        let memory = Memory::default();
        let _service = serve(&back, &memory, policy());
        let (_relay, line) = relay(&front, &back);
        memory.set(trick);
        *line.lock().unwrap() = wire;
        let said = why(create(&scratch.file(), counter(&front)));
        memory.set(Trick::None);
        *line.lock().unwrap() = Line::Fine;
        assert_eq!((said, scratch.file().exists()), (expected, kept));
        if kept {
            let opened = open(&scratch.file(), counter(&front));
            match known {
                true => assert_eq!(texts(&ready(opened)), [""; 0]),
                false => assert_eq!(why(opened), StoreError::Unanchored),
            }
        }
    }
}

#[test]
fn too_many_changes_and_too_many_chambers_are_told_apart() {
    let scratch = Scratch::new();
    let folder = scratch.folder("service");
    let mut strict = policy();
    strict.changes_at_once = 3;
    strict.one_more_after = Duration::from_millis(1_500);
    strict.stores_per_user = 1;
    let _service = serve(&folder, &Memory::default(), strict);
    let mut live = ready(create(&scratch.file(), counter(&folder)));
    let second = scratch.0.join("second.db");
    assert_eq!(why(create(&second, counter(&folder))), StoreError::NoRoom);
    assert!(!second.exists());
    assert_eq!(add(&mut live, "one"), None);
    assert_eq!(add(&mut live, "two"), None);
    for _ in 0..3 {
        assert_eq!(add(&mut live, "three"), Some(StoreError::TryLater));
    }
    assert_eq!(texts(&live), ["one", "two"]);
    sleep(Duration::from_millis(1_600));
    assert_eq!(add(&mut live, "three"), None, "the same chamber goes on");
    drop(live);
    let live = ready(open(&scratch.file(), counter(&folder)));
    assert_eq!(texts(&live), ["one", "three", "two"]);
}

#[test]
fn wear_is_passed_on_and_never_guessed() {
    let scratch = Scratch::new();
    let folder = scratch.folder("service");
    let memory = Memory::default();
    let service = serve(&folder, &memory, policy());
    let live = ready(create(&scratch.file(), counter(&folder)));
    assert_eq!(live.wear(), Ok(None));
    for (left, warn) in [(3_122, false), (600, true), (0, true)] {
        memory.0.lock().unwrap().wear = Some((left, warn));
        assert_eq!(live.wear(), Ok(Some(Wear { left, warn })));
    }
    let unknown = Err(LiveError::Store(StoreError::AnchorUnavailable));
    memory.set(Trick::Dead);
    assert_eq!(live.wear(), unknown);
    memory.set(Trick::None);
    drop(service);
    assert_eq!(live.wear(), unknown);
}

/// Whoever listens in the service's place gets no question at all.
#[test]
fn trouble_has_a_reason_and_an_impostor_is_asked_nothing() {
    let scratch = Scratch::new();
    let folder = scratch.folder("service");
    let memory = Memory::default();
    assert_eq!(counter(&folder).trouble(), Some(Trouble::NotRunning));
    let service = serve(&folder, &memory, policy());
    assert_eq!(counter(&folder).trouble(), None);
    memory.0.lock().unwrap().wear = Some((9, false));
    assert_eq!(counter(&folder).trouble(), None);
    drop(ready(create(&scratch.file(), counter(&folder))));

    // To Vault this service runs as another user than it should.
    let other = || KeyringCounter::new(&folder, me() + 1).with_patience(PATIENCE);
    let asked = memory.0.lock().unwrap().asked;
    assert_eq!(other().trouble(), Some(Trouble::Impostor));
    let refused = why(open(&scratch.file(), other()));
    assert_eq!(refused, StoreError::AnchorUnavailable);
    let refused = why(create(&scratch.0.join("new.db"), other()));
    assert_eq!(refused, StoreError::Interrupted);
    assert_eq!(memory.0.lock().unwrap().asked, asked);

    memory.set(Trick::Dead);
    assert_eq!(counter(&folder).trouble(), Some(Trouble::NoCounter));
    let refused = why(open(&scratch.file(), counter(&folder)));
    assert_eq!(refused, StoreError::AnchorUnavailable, "and not unknown");
    memory.set(Trick::None);
    drop(service);
    // This user is not on the list.
    let others = Policy::new([me() + 1]).unwrap();
    let _service = serve(&folder, &memory, others);
    assert_eq!(counter(&folder).trouble(), Some(Trouble::Silent));
    let refused = why(open(&scratch.file(), counter(&folder)));
    assert_eq!(refused, StoreError::AnchorUnavailable);
}

/// Vault relies on this: a change that it gave up on never happens after a
/// later question was answered.
#[test]
fn what_was_given_up_on_does_not_happen_later() {
    let scratch = Scratch::new();
    let folder = scratch.folder("service");
    let memory = Memory::default();
    let _service = serve(&folder, &memory, policy());
    let file = scratch.file();
    let mut live = ready(create(&file, counter(&folder)));
    // The counter hangs for longer than Vault waits, and then goes on.
    let hold = memory.0.lock().unwrap();
    let said = add(&mut live, "late");
    drop(live);
    drop(hold);
    assert_eq!(said, Some(StoreError::Interrupted));
    let live = ready(open(&file, counter(&folder)));
    let first = (texts(&live), live.mark());
    drop(live);
    for _ in 0..5 {
        sleep(Duration::from_millis(50));
        let live = ready(open(&file, counter(&folder)));
        assert_eq!((texts(&live), live.mark()), first);
    }
}

#[test]
fn two_chambers_save_at_the_same_time() {
    let scratch = Scratch::new();
    let folder = scratch.folder("service");
    let _service = serve(&folder, &Memory::default(), policy());
    let files = ["one.db", "two.db"].map(|name| scratch.0.join(name));
    std::thread::scope(|scope| {
        for file in &files {
            scope.spawn(|| {
                let mut live = ready(create(file, counter(&folder)));
                for number in 10..20 {
                    assert_eq!(add(&mut live, &format!("{number}")), None);
                }
            });
        }
    });
    for file in &files {
        let live: Live = ready(open(file, counter(&folder)));
        assert_eq!((texts(&live).len(), live.mark().generation), (10, 11));
    }
}

/// The counter is new and empty, and a person restores a copy.
#[test]
fn a_chamber_is_restored_when_the_service_does_not_know_it() {
    let scratch = Scratch::new();
    let folder = scratch.folder("service");
    let service = serve(&folder, &Memory::default(), policy());
    let file = scratch.file();
    let mut live = ready(create(&file, counter(&folder)));
    assert_eq!(add(&mut live, "one"), None);
    drop((live, service));
    let _service = serve(&folder, &Memory::default(), policy());
    assert_eq!(why(open(&file, counter(&folder))), StoreError::Unanchored);
    let state = check(&file, &counter(&folder), chamber());
    assert_eq!(state, Err(StoreError::Unanchored));
    let unlock = Unlock::Key(key());
    let mark = review_backup(&file, &unlock, chamber()).unwrap()[0].mark();
    let new = scratch.0.join("new.db");
    let counted = counter(&folder);
    drop(restore_backup(&file, &new, &unlock, counted, chamber(), mark).unwrap());
    let mut live = ready(open(&new, counter(&folder)));
    assert_eq!(add(&mut live, "two"), None);
    assert_eq!(texts(&live), ["one", "two"]);
    assert_eq!(why(open(&file, counter(&folder))), StoreError::Unanchored);
}

/// The relay itself passes things on correctly.
#[test]
fn the_line_is_fine_by_default() {
    let scratch = Scratch::new();
    let (front, back) = (scratch.folder("front"), scratch.folder("back"));
    let _service = serve(&back, &Memory::default(), policy());
    let (_relay, line) = relay(&front, &back);
    let mut client = Client::new(&front, me());
    client.patience = PATIENCE;
    let store = StoreLabel([1; 16]);
    assert_eq!(client.ask(Request::Read(store)), Ok(Answer::Unknown));
    for wire in [
        Line::LosesTheRequest,
        Line::CutsTheAnswer,
        Line::GarblesTheAnswer,
    ] {
        *line.lock().unwrap() = wire;
        assert_eq!(
            client.ask(Request::Wear),
            Err(NoAnswer::Unclear),
            "{wire:?}"
        );
    }
}
