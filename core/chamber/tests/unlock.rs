// SPDX-License-Identifier: GPL-3.0-only
//! Opening a chamber with a passphrase or a recovery key, and changing them.
//! Synthetic secrets only.

mod support;

use goreecloud_vault_catalog::RecordKind;
use goreecloud_vault_chamber::live::{LiveChamber, LiveError};
use goreecloud_vault_chamber::store::{ChamberStore, StoreError, restore_backup, review_backup};
use goreecloud_vault_chamber::unlock::{ChamberKey, RecoveryKey, Unlock};
use rusqlite::{Connection, params};
use support::{Fault, PASSPHRASE, Scratch, TestAnchor, chamber, passphrase, secrets};

const NEW_PASSPHRASE: &str = "another synthetic passphrase";

type Live = LiveChamber<TestAnchor>;

fn create(scratch: &Scratch, key: ChamberKey) -> Live {
    let anchor = scratch.anchor.clone();
    let mut live = LiveChamber::create(&scratch.file(), key, anchor, chamber()).unwrap();
    add(&mut live).unwrap();
    live
}

fn add(live: &mut Live) -> Result<(), LiveError> {
    let payload = b"SYNTHETIC-PAYLOAD".to_vec().into();
    live.change(|draft| draft.add_record(RecordKind::Password, payload))
        .map(drop)
}

/// A new passphrase for this chamber, with the recovery key typed back.
fn new_secrets(live: &Live) -> (ChamberKey, RecoveryKey) {
    let proposal = live.propose(&passphrase(NEW_PASSPHRASE), false).unwrap();
    let written = proposal.recovery_text();
    let recovery = RecoveryKey::parse(&written).unwrap();
    (proposal.confirm(&written).unwrap(), recovery)
}

fn open(scratch: &Scratch, unlock: &Unlock) -> Result<usize, StoreError> {
    match LiveChamber::open(&scratch.file(), unlock, scratch.anchor.clone(), chamber()) {
        Ok(live) => Ok(live.contents().items().len()),
        Err(LiveError::Store(error)) => Err(error),
        Err(other) => panic!("{other:?}"),
    }
}

fn open_with(scratch: &Scratch, text: &str) -> Result<usize, StoreError> {
    open(scratch, &Unlock::Passphrase(&passphrase(text)))
}

const WRONG: Result<usize, StoreError> = Err(StoreError::Unreadable);

#[test]
fn the_passphrase_and_the_recovery_key_each_open_the_chamber() {
    let scratch = Scratch::new();
    let (key, recovery) = secrets(PASSPHRASE);
    drop(create(&scratch, key));
    let typed = recovery.to_text().to_lowercase().replace('-', "");
    let typed = RecoveryKey::parse(&typed).unwrap();
    assert_eq!(open_with(&scratch, PASSPHRASE), Ok(1));
    assert_eq!(open(&scratch, &Unlock::Recovery(&typed)), Ok(1));

    let (_, other) = secrets(PASSPHRASE);
    assert_eq!(open_with(&scratch, "Synthetic passphrase only"), WRONG);
    assert_eq!(open(&scratch, &Unlock::Recovery(&other)), WRONG);
    assert_eq!(open_with(&scratch, PASSPHRASE), Ok(1), "still opens");
}

/// Asking once more who a person is, while the chamber is open.
#[test]
fn an_open_chamber_knows_its_own_passphrase() {
    let scratch = Scratch::new();
    let mut live = create(&scratch, secrets(PASSPHRASE).0);
    let knows = |live: &Live, text: &str| live.opens_with(&passphrase(text)).unwrap();
    assert!(knows(&live, PASSPHRASE));
    assert!(!knows(&live, NEW_PASSPHRASE));
    let (key, _) = new_secrets(&live);
    assert!(knows(&live, PASSPHRASE), "nothing is changed yet");
    live.change_key(key).unwrap();
    assert!(!knows(&live, PASSPHRASE));
    assert!(knows(&live, NEW_PASSPHRASE));
}

/// A forgotten passphrase: open with the recovery key and choose a new one.
/// Afterwards none of the earlier secrets open this save or any later one.
#[test]
fn changing_the_passphrase_replaces_every_earlier_secret() {
    let scratch = Scratch::new();
    let (old_key, old_recovery) = secrets(PASSPHRASE);
    drop(create(&scratch, old_key.clone()));
    let unlock = Unlock::Recovery(&old_recovery);
    let anchor = scratch.anchor.clone();
    let mut live = LiveChamber::open(&scratch.file(), &unlock, anchor, chamber()).unwrap();
    let (new_key, new_recovery) = new_secrets(&live);
    live.change_key(new_key).unwrap();
    add(&mut live).unwrap();
    let kept = live.key().clone();
    drop(live);

    assert_eq!(open_with(&scratch, PASSPHRASE), WRONG);
    assert_eq!(open(&scratch, &Unlock::Recovery(&old_recovery)), WRONG);
    assert_eq!(open(&scratch, &Unlock::Key(&old_key)), WRONG);
    assert_eq!(open_with(&scratch, NEW_PASSPHRASE), Ok(2));
    assert_eq!(open(&scratch, &Unlock::Recovery(&new_recovery)), Ok(2));
    assert_eq!(open(&scratch, &Unlock::Key(&kept)), Ok(2));
}

#[test]
fn an_interrupted_change_leaves_exactly_one_passphrase() {
    for (fault, working, other) in [
        (Fault::BeforeAdvance, PASSPHRASE, NEW_PASSPHRASE),
        (Fault::AfterAdvance, NEW_PASSPHRASE, PASSPHRASE),
    ] {
        let scratch = Scratch::new();
        let mut live = create(&scratch, secrets(PASSPHRASE).0);
        scratch.anchor.fault.set(fault);
        let unclear = live.change_key(new_secrets(&live).0);
        assert_eq!(unclear, Err(LiveError::Store(StoreError::Interrupted)));
        assert!(add(&mut live).is_err(), "must be reopened first");
        drop(live);
        scratch.anchor.fault.set(Fault::None);
        // The wrong one first: failing must not remove the save that counts.
        assert_eq!(open_with(&scratch, other), WRONG, "{fault:?}");
        assert_eq!(open_with(&scratch, working), Ok(1), "{fault:?}");
        assert_eq!(open_with(&scratch, other), WRONG, "{fault:?}");
    }
}

/// Old locks put onto a newer save must not bring the old passphrase back.
#[test]
fn locks_of_another_save_are_refused() {
    let scratch = Scratch::new();
    let sealed = || -> Vec<u8> {
        let db = Connection::open(scratch.file()).unwrap();
        db.query_row("SELECT sealed FROM chamber", [], |row| row.get(0))
            .unwrap()
    };
    let (old_key, _) = secrets(PASSPHRASE);
    drop(create(&scratch, old_key.clone()));
    let before = sealed();
    let anchor = scratch.anchor.clone();
    let unlock = Unlock::Key(&old_key);
    let mut live = LiveChamber::open(&scratch.file(), &unlock, anchor, chamber()).unwrap();
    let (new_key, _) = new_secrets(&live);
    live.change_key(new_key.clone()).unwrap();
    drop(live);
    let mut mixed = sealed();
    let locks = 84..84 + 2 * 88;
    assert_ne!(mixed[locks.clone()], before[locks.clone()]);
    mixed[locks.clone()].copy_from_slice(&before[locks]);
    let db = Connection::open(scratch.file()).unwrap();
    db.execute("UPDATE chamber SET sealed = ?1", params![mixed])
        .unwrap();
    drop(db);
    assert_eq!(open_with(&scratch, PASSPHRASE), WRONG);
    assert_eq!(open_with(&scratch, NEW_PASSPHRASE), WRONG);
    assert_eq!(open(&scratch, &Unlock::Key(&new_key)), WRONG);
}

/// Not a success: whoever has an old copy and its passphrase can read that copy.
#[test]
fn limit_an_old_copy_still_opens_with_its_old_secrets() {
    let scratch = Scratch::new();
    let (key, recovery) = secrets(PASSPHRASE);
    drop(create(&scratch, key.clone()));
    let backup = scratch.dir.join("backup.db");
    std::fs::copy(scratch.file(), &backup).unwrap();
    let anchor = || scratch.anchor.clone();
    let unlock = Unlock::Key(&key);
    let mut live = LiveChamber::open(&scratch.file(), &unlock, anchor(), chamber()).unwrap();
    live.change_key(new_secrets(&live).0).unwrap();

    let new = passphrase(NEW_PASSPHRASE);
    let refused = review_backup(&backup, &Unlock::Passphrase(&new), chamber());
    assert_eq!(refused.err(), Some(StoreError::Unreadable));
    let unlock = Unlock::Recovery(&recovery);
    let accepted = review_backup(&backup, &unlock, chamber()).unwrap()[0].mark();
    let restored = scratch.dir.join("restored.db");
    drop(restore_backup(&backup, &restored, &unlock, anchor(), chamber(), accepted).unwrap());
    // Both of the backup's secrets carry over to the restored chamber.
    let secret = passphrase(PASSPHRASE);
    for unlock in [Unlock::Passphrase(&secret), unlock] {
        let (_, found) = ChamberStore::open(&restored, &unlock, anchor(), chamber()).unwrap();
        assert_eq!(found.contents.items().len(), 1);
    }
}

#[test]
fn no_secret_reaches_the_disk() {
    let scratch = Scratch::new();
    let (key, recovery) = secrets(PASSPHRASE);
    let mut live = create(&scratch, key);
    live.change_key(new_secrets(&live).0).unwrap();
    let written = recovery.to_text();
    let mut files = 0;
    for entry in std::fs::read_dir(&scratch.dir).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        for text in [PASSPHRASE, NEW_PASSPHRASE, &written, "SYNTHETIC-PAYLOAD"] {
            assert!(!bytes.windows(text.len()).any(|w| w == text.as_bytes()));
        }
        files += 1;
    }
    assert!(files > 1);
}

/// A shortage of memory must not look like a wrong passphrase or a crash.
#[cfg(target_os = "linux")]
#[test]
fn too_little_memory_is_named_as_such() {
    let scratch = Scratch::new();
    drop(create(&scratch, secrets(PASSPHRASE).0));
    let script = "ulimit -v 250000; exec \"$0\" --exact short_of_memory --nocapture";
    let done = std::process::Command::new("sh")
        .args(["-c", script])
        .arg(std::env::current_exe().unwrap())
        .env("VAULT_CHAMBER_TEST_DIR", &scratch.dir)
        .output()
        .unwrap();
    assert!(done.status.success());
    assert!(String::from_utf8_lossy(&done.stdout).contains("said: NoMemory"));
    assert_eq!(open_with(&scratch, PASSPHRASE), Ok(1));
}

/// Helper process for the test above. Does nothing in an ordinary run.
#[test]
fn short_of_memory() {
    let Some(dir) = std::env::var_os("VAULT_CHAMBER_TEST_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let anchor = TestAnchor::at(&dir.join("anchor.db"));
    let secret = passphrase(PASSPHRASE);
    let unlock = Unlock::Passphrase(&secret);
    let opened = ChamberStore::open(&dir.join("chamber.db"), &unlock, anchor, chamber());
    println!("\nsaid: {:?}", opened.err().unwrap());
}

/// At the counter's limit a passphrase cannot be changed, and nobody may be
/// left with a new one that does not work.
#[test]
fn at_the_write_limit_the_passphrase_stays_as_it_was() {
    let scratch = Scratch::new();
    let mut live = create(&scratch, secrets(PASSPHRASE).0);
    scratch.anchor.limit.set(Some(scratch.anchor.changes.get()));
    let refused = Err(LiveError::Store(StoreError::LimitReached));
    assert_eq!(live.change_key(new_secrets(&live).0), refused);
    assert_eq!(add(&mut live), refused);
    assert_eq!(
        live.contents().items().len(),
        1,
        "memory does not run ahead"
    );
    assert_eq!(live.wear().unwrap().map(|wear| wear.left), Some(0));
    drop(live);
    assert_eq!(
        open_with(&scratch, NEW_PASSPHRASE),
        Err(StoreError::Unreadable)
    );
    assert_eq!(open_with(&scratch, PASSPHRASE), Ok(1));
}

/// The same when the counter asks to wait: the old passphrase keeps working,
/// and the same new one can be used later.
#[test]
fn a_passphrase_change_can_be_repeated_after_waiting() {
    let scratch = Scratch::new();
    let mut live = create(&scratch, secrets(PASSPHRASE).0);
    let new_key = new_secrets(&live).0;
    scratch.anchor.fault.set(Fault::Later);
    let refused = Err(LiveError::Store(StoreError::TryLater));
    assert_eq!(live.change_key(new_key.clone()), refused);
    assert_eq!(add(&mut live), refused);
    assert_eq!(live.contents().items().len(), 1);
    scratch.anchor.fault.set(Fault::None);
    live.change_key(new_key).unwrap();
    add(&mut live).unwrap();
    drop(live);
    assert_eq!(open_with(&scratch, PASSPHRASE), WRONG);
    assert_eq!(open_with(&scratch, NEW_PASSPHRASE), Ok(2));
}

/// Computed here from the numbers in the format document. The tests inside the
/// crate use quick locks, so this is what holds the real ones to their cost.
#[test]
fn each_lock_costs_what_the_format_says() {
    use argon2::{Algorithm, Argon2, Params, Version};
    use chacha20poly1305::aead::{Aead, KeyInit, Payload};
    use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};

    let scratch = Scratch::new();
    let (key, _) = secrets(PASSPHRASE);
    let live = create(&scratch, key);
    let sealed = live.copy().unwrap().unwrap();
    let lock = &sealed[84..84 + 88];
    let params = Params::new(256 * 1024, 3, 1, Some(32)).unwrap();
    let mut wrapping = [0; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(PASSPHRASE.as_bytes(), &lock[..16], &mut wrapping)
        .unwrap();
    let open = |key: &[u8; 32], nonce: &[u8], msg: &[u8], aad: &[u8]| {
        let nonce: [u8; 24] = nonce.try_into().unwrap();
        XChaCha20Poly1305::new(&Key::from(*key))
            .decrypt(&XNonce::from(nonce), Payload { msg, aad })
            .ok()
    };
    let key = open(&wrapping, &lock[16..40], &lock[40..], b"GCVLOCK1").unwrap();
    let key: [u8; 32] = key.try_into().unwrap();
    let text = open(&key, &sealed[44..68], &sealed[260..], &sealed[..260]);
    assert!(text.is_some_and(|text| text.len() % 4096 == 0));
}
