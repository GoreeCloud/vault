// SPDX-License-Identifier: GPL-3.0-only
//! A website, a browser and a phone, all of them made up. The keys of the phone
//! are in memory here and protect nothing.

use base64ct::{Base64UrlUnpadded, Encoding};
use goreecloud_vault_app::folder::Folder;
use goreecloud_vault_app::vault::{
    Account, Ask, Asking, Clock, Device, DeviceKeys, Effect, Home, New, PasskeyAsk, PasskeyRow,
    Place, Saving, Secret, This, Vault, View, Website, WebsiteAsk,
};
use goreecloud_vault_catalog::{ChamberId, RecordKind};
use goreecloud_vault_chamber::store::review_backup;
use goreecloud_vault_chamber::unlock::{Passphrase, Unlock};
use goreecloud_vault_passkeys::Refusal;
use p256::ecdsa::signature::{Signer, Verifier};
use p256::ecdsa::{Signature, SigningKey, VerifyingKey};
use p256::pkcs8::DecodePublicKey;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

const PHRASE: &str = "made-up words for a test";
const NOON: u64 = 1_798_027_200;
const SITE: &str = "id.example.org";
const PAGE: &str = "https://id.example.org";

/// What the protected place of a phone would hold.
#[derive(Default)]
struct Chip {
    keys: Mutex<BTreeMap<Vec<u8>, SigningKey>>,
    /// Nobody touched the sensor.
    untouched: Mutex<bool>,
}

impl Chip {
    fn make(&self, id: &[u8]) {
        let mut bytes = [0; 32];
        bytes[..4].copy_from_slice(&id[..4]);
        bytes[31] = 1;
        let key = SigningKey::from_slice(&bytes).unwrap();
        self.keys.lock().unwrap().insert(id.to_vec(), key);
    }

    fn count(&self) -> usize {
        self.keys.lock().unwrap().len()
    }
}

impl DeviceKeys for Chip {
    fn all(&self) -> Option<Vec<Vec<u8>>> {
        Some(self.keys.lock().unwrap().keys().cloned().collect())
    }

    fn public(&self, id: &[u8]) -> Option<[u8; 65]> {
        let keys = self.keys.lock().unwrap();
        let point = keys.get(id)?.verifying_key().to_sec1_point(false);
        point.as_bytes().try_into().ok()
    }

    fn sign(&self, id: &[u8], message: &[u8]) -> Option<Vec<u8>> {
        if *self.untouched.lock().unwrap() {
            return None;
        }
        let signature: Signature = self.keys.lock().unwrap().get(id)?.sign(message);
        Some(signature.to_der().as_bytes().to_vec())
    }

    fn remove(&self, id: &[u8]) -> bool {
        self.keys.lock().unwrap().remove(id).is_some()
    }
}

struct Phone {
    path: PathBuf,
    vault: Option<Vault>,
    time: Arc<AtomicU64>,
    chip: Arc<Chip>,
}

impl Drop for Phone {
    fn drop(&mut self) {
        self.vault = None;
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn secret(text: &str) -> Secret {
    Secret::new(text.to_owned())
}

fn text(bytes: &[u8]) -> String {
    Base64UrlUnpadded::encode_string(bytes)
}

fn bytes(value: &Value) -> Vec<u8> {
    Base64UrlUnpadded::decode_vec(value.as_str().unwrap()).unwrap()
}

/// What a website sends to add a passkey for this account.
fn wish(user: &str, known: &[&[u8]]) -> String {
    let known = known
        .iter()
        .map(|id| json!({"type": "public-key", "id": text(id)}));
    json!({
        "rp": {"id": SITE, "name": "Made up"},
        "user": {"id": text(user.as_bytes()), "name": user, "displayName": ""},
        "challenge": text(&[7; 32]),
        "pubKeyCredParams": [{"type": "public-key", "alg": -7}],
        "excludeCredentials": known.collect::<Vec<_>>(),
        "authenticatorSelection": {"userVerification": "required"},
    })
    .to_string()
}

fn entry(wanted: &[&[u8]]) -> String {
    let wanted = wanted
        .iter()
        .map(|id| json!({"type": "public-key", "id": text(id)}));
    json!({
        "rpId": SITE,
        "challenge": text(&[8; 32]),
        "allowCredentials": wanted.collect::<Vec<_>>(),
        "userVerification": "required",
    })
    .to_string()
}

fn asking(json: String) -> Asking {
    Asking {
        json,
        origin: PAGE.into(),
        hash: [5; 32],
    }
}

/// What the website keeps of a new passkey.
struct Known {
    id: Vec<u8>,
    key: VerifyingKey,
    flags: u8,
}

fn known(answer: &str) -> Known {
    let answer: Value = serde_json::from_str(answer).unwrap();
    let key = bytes(&answer["response"]["publicKey"]);
    Known {
        id: bytes(&answer["id"]),
        key: VerifyingKey::from_public_key_der(&key).unwrap(),
        flags: bytes(&answer["response"]["authenticatorData"])[32],
    }
}

/// The website checks the signature. The second byte says what it was told.
fn signed_in(answer: &str, known: &Known) -> u8 {
    let answer: Value = serde_json::from_str(answer).unwrap();
    assert_eq!(bytes(&answer["id"]), known.id);
    let about = bytes(&answer["response"]["authenticatorData"]);
    let signature = Signature::from_der(&bytes(&answer["response"]["signature"])).unwrap();
    let message = [&about[..], &[5; 32]].concat();
    known.key.verify(&message, &signature).unwrap();
    about[32]
}

fn names(rows: &[PasskeyRow]) -> Vec<&str> {
    rows.iter().map(|row| &*row.name).collect()
}

impl Phone {
    fn ready() -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("vault-websites-test-{}-{number}", std::process::id());
        let mut phone = Self {
            path: std::env::temp_dir().join(name),
            vault: None,
            time: Arc::new(AtomicU64::new(NOON)),
            chip: Arc::default(),
        };
        phone.start();
        phone.ask(Ask::Choose(secret(PHRASE)));
        let groups: Vec<_> = phone.view().groups.iter().map(|g| g.to_string()).collect();
        phone.ask(Ask::WroteItDown);
        phone.ask(Ask::Confirm(secret(&groups.join("-"))));
        phone.open();
        phone
    }

    fn start(&mut self) {
        self.vault = None;
        let time = self.time.clone();
        let clock: Clock = Arc::new(move || time.load(Ordering::Relaxed));
        let folder = Folder::open(&self.path).unwrap();
        let mut vault = Vault::new(folder, clock, Device::Phone);
        vault.is_on(This {
            name: "Made-up Phone".into(),
            ..This::default()
        });
        self.vault = Some(vault.with_keys(self.chip.clone()));
    }

    fn open(&mut self) {
        self.ask(Ask::Unlock(secret(PHRASE), false));
        assert_eq!(self.view().place, Place::Open, "{:?}", self.view().note);
    }

    fn view(&self) -> &View {
        self.vault.as_ref().unwrap().view()
    }

    fn ask(&mut self, ask: Ask) -> Effect {
        self.vault.as_mut().unwrap().handle(ask)
    }

    /// How many private keys of passkeys the file of the vault holds.
    fn keys_in_a_backup(&mut self) -> usize {
        self.ask(Ask::BackUp);
        let phrase = Passphrase::new(PHRASE).unwrap();
        let (file, unlock) = (
            self.path.join("backups/backup-1.db"),
            Unlock::Passphrase(&phrase),
        );
        let saves = review_backup(&file, &unlock, ChamberId::new(1).unwrap()).unwrap();
        let contents = saves[0].contents();
        let kinds = contents
            .items()
            .filter_map(|item| contents.values(item).next());
        kinds
            .filter(|value| value.kind == RecordKind::Passkey)
            .count()
    }

    fn website(&mut self, ask: WebsiteAsk) -> Website {
        match self.ask(Ask::Website(ask)) {
            Effect::Website(answer) => answer,
            _ => panic!("the vault is not open"),
        }
    }

    fn login(&mut self, name: &str, user: &str) -> u32 {
        self.ask(Ask::Edit(false));
        self.ask(Ask::Save([name, user, SITE, ""].map(str::to_owned)));
        self.view().picked.as_ref().unwrap().0
    }

    fn passkeys(&mut self, login: u32) -> Vec<PasskeyRow> {
        self.ask(Ask::Pick(login));
        self.view().picked.as_ref().unwrap().1.passkeys.clone()
    }

    fn saving(&mut self, json: &str) -> Result<Saving, Refusal> {
        let (json, origin) = (json.into(), PAGE.into());
        match self.website(WebsiteAsk::Save { json, origin }) {
            Website::Saving(saving) => Ok(saving),
            Website::Refused(why) => Err(why),
            _ => panic!("no answer to what was asked"),
        }
    }

    fn save_with(&mut self, json: &str, id: [u8; 32], home: Home, on_device: bool) -> Website {
        let name = String::new();
        let new = New {
            id,
            home,
            name,
            on_device,
        };
        self.website(WebsiteAsk::SaveNow(asking(json.into()), Box::new(new)))
    }

    /// All of it, as the app does it. `true` for a key of this phone.
    fn save(&mut self, user: &str, home: Home, on_device: bool) -> Known {
        let json = wish(user, &[]);
        let id = self.saving(&json).unwrap().id;
        if on_device {
            self.chip.make(&id);
        }
        match self.save_with(&json, id, home, on_device) {
            Website::Answer(answer) => known(&answer),
            Website::Refused(why) => panic!("{why:?}"),
            _ => panic!("{:?}", self.view().note),
        }
    }

    fn accounts(&mut self, json: &str, origin: &str) -> Result<Vec<Account>, Refusal> {
        let (json, origin) = (json.into(), origin.into());
        match self.website(WebsiteAsk::Accounts { json, origin }) {
            Website::Accounts(accounts) => Ok(accounts),
            Website::Refused(why) => Err(why),
            _ => panic!("no answer to what was asked"),
        }
    }

    fn offered(&mut self, json: &str, user: &str) -> Vec<PasskeyRow> {
        let ask = WebsiteAsk::SignIn {
            json: json.into(),
            origin: PAGE.into(),
            user: user.into(),
        };
        match self.website(ask) {
            Website::Offer(offer) => offer.ready,
            _ => panic!("no offer"),
        }
    }

    fn sign(&mut self, json: &str, id: u32) -> Result<String, Refusal> {
        match self.website(WebsiteAsk::SignNow(asking(json.into()), id)) {
            Website::Answer(answer) => Ok(answer),
            Website::Refused(why) => Err(why),
            _ => panic!("no answer to what was asked"),
        }
    }
}

#[test]
fn a_passkey_of_this_phone_from_saving_to_signing_in() {
    let mut phone = Phone::ready();
    let login = phone.login("Made-up Identity", "ada");
    let saving = phone.saving(&wish("ada", &[])).unwrap();
    assert_eq!((&*saving.address, &*saving.account), (SITE, "ada"));
    assert_eq!(saving.login, Some((login, "Made-up Identity".into())));
    assert!(saving.fits && saving.passkeys.is_empty());
    assert_eq!(
        saving.names,
        ("Made-up Phone".into(), "Made-up Phone".into())
    );

    let known = phone.save("ada", Home::Into(login), true);
    // There, checked, a key follows. It cannot be copied.
    assert_eq!(known.flags, 0x45);
    assert_eq!(names(&phone.passkeys(login)), ["Made-up Phone"]);
    // The next one gets another name.
    let saving = phone.saving(&wish("ada", &[])).unwrap();
    assert_eq!(
        saving.names,
        ("Made-up Phone 2".into(), "Made-up Phone".into())
    );
    assert_eq!(names(&saving.passkeys), ["Made-up Phone"]);
    assert_eq!(phone.view().total, 1);

    // It is still there after the app was ended, and signs.
    phone.start();
    phone.open();
    let json = entry(&[]);
    let accounts = phone.accounts(&json, PAGE).unwrap();
    let (user, name) = (b"ada".to_vec(), "ada".into());
    assert_eq!(accounts, [Account { user, name }]);
    let offered = phone.offered(&json, "ada");
    assert_eq!((offered.len(), &*offered[0].used), (1, "Never"));
    let answer = phone.sign(&json, offered[0].id).unwrap();
    assert_eq!(signed_in(&answer, &known), 0x05);
    assert_eq!(phone.offered(&json, "ada")[0].used, "Today");
}

#[test]
fn a_passkey_in_the_vault_is_in_backups_and_on_no_list() {
    let mut phone = Phone::ready();
    let known = phone.save("ada", Home::Separate, false);
    // It can be copied, and there is no copy yet.
    assert_eq!((known.flags, phone.chip.count()), (0x4d, 0));
    let rows = &phone.view().rows;
    assert_eq!((rows.len(), &*rows[0].name, rows[0].passkeys), (1, SITE, 1));
    assert_eq!(phone.view().total, 1);

    let json = entry(&[&known.id]);
    let id = phone.offered(&json, "ada")[0].id;
    let answer = phone.sign(&json, id).unwrap();
    assert_eq!(signed_in(&answer, &known), 0x0d);
    phone.ask(Ask::BackUp);
    assert!(phone.view().backups[0].text.ends_with("1 item."));
    let id = phone.offered(&json, "ada")[0].id;
    let answer = phone.sign(&json, id).unwrap();
    assert_eq!(signed_in(&answer, &known), 0x1d);
}

#[test]
fn removing_a_passkey_removes_its_key_and_no_other() {
    let mut phone = Phone::ready();
    let login = phone.login("Made-up Identity", "ada");
    phone.save("ada", Home::Into(login), true);
    phone.save("ada", Home::Into(login), true);
    phone.save("ada", Home::Into(login), false);
    let other = phone.save("ada", Home::Into(login), false);
    for left in [3, 2, 1] {
        let id = phone.passkeys(login)[0].id;
        phone.ask(Ask::Passkey(PasskeyAsk::Aside(id, true)));
        let chip = phone.chip.count();
        phone.ask(Ask::Passkey(PasskeyAsk::Remove(id)));
        assert_eq!(phone.chip.count(), chip, "removed before anybody agreed");
        phone.ask(Ask::Passkey(PasskeyAsk::Remove(id)));
        assert_eq!(phone.view().note.text, "Removed.");
        assert_eq!(phone.passkeys(login).len(), left);
    }
    assert_eq!(phone.chip.count(), 0);
    // The one that is left still works, and nothing of the others is there.
    let json = entry(&[]);
    let offered = phone.offered(&json, "ada");
    assert_eq!(offered.len(), 1);
    signed_in(&phone.sign(&json, offered[0].id).unwrap(), &other);
    assert_eq!(phone.view().total, 1);
    assert_eq!(phone.keys_in_a_backup(), 1);
}

#[test]
fn the_new_one_takes_the_place_of_another() {
    let mut phone = Phone::ready();
    let login = phone.login("Made-up Identity", "ada");
    let old = phone.save("ada", Home::Into(login), true);
    // Another login is open meanwhile, because somebody looked at it.
    phone.login("Forum", "somebody");
    let saving = phone.saving(&wish("ada", &[&old.id]));
    assert_eq!(saving.err(), Some(Refusal::Exists));
    let row = phone.saving(&wish("ada", &[])).unwrap().passkeys[0].id;
    let new = phone.save("ada", Home::InsteadOf(row), true);
    let rows = phone.passkeys(login);
    assert_eq!(
        (names(&rows), rows[1].aside),
        (vec!["Made-up Phone 2", "Made-up Phone"], true)
    );
    // The website may know the old one, which a person wants no more.
    assert!(phone.saving(&wish("ada", &[&old.id])).is_ok());
    assert_eq!(
        phone.saving(&wish("ada", &[&new.id])).err(),
        Some(Refusal::Exists)
    );
    let json = entry(&[]);
    let offered = phone.offered(&json, "ada");
    assert_eq!(offered.len(), 1);
    signed_in(&phone.sign(&json, offered[0].id).unwrap(), &new);
}

#[test]
fn two_people_at_one_website() {
    let mut phone = Phone::ready();
    let ada = phone.save("ada", Home::Separate, true);
    let bob = phone.save("bob", Home::Separate, false);
    let json = entry(&[]);
    let accounts = phone.accounts(&json, PAGE).unwrap();
    let mut both: Vec<_> = accounts.iter().map(|account| &*account.name).collect();
    both.sort_unstable();
    assert_eq!(both, ["ada", "bob"]);
    for (user, known) in [("ada", &ada), ("bob", &bob)] {
        let offered = phone.offered(&json, user);
        assert_eq!(offered.len(), 1);
        signed_in(&phone.sign(&json, offered[0].id).unwrap(), known);
    }
    assert!(phone.offered(&json, "eve").is_empty());
    // The website asks for one of them only.
    let json = entry(&[&bob.id]);
    assert_eq!(phone.accounts(&json, PAGE).unwrap().len(), 1);
    let id = phone.offered(&entry(&[]), "ada")[0].id;
    assert_eq!(phone.sign(&json, id).err(), Some(Refusal::NotAsked));
}

#[test]
fn nobody_else_gets_an_answer() {
    let mut phone = Phone::ready();
    phone.save("ada", Home::Separate, true);
    let json = entry(&[]);
    assert_eq!(
        phone
            .accounts(&json, "https://id.example.org:8443")
            .unwrap()
            .len(),
        1
    );
    // The one above it may not, and neither may one that looks like it.
    for page in [
        "https://example.org",
        "https://id.example.org.evil.example",
        "https://xid.example.org",
        "http://id.example.org",
        "id.example.org",
        "null",
    ] {
        assert_eq!(phone.accounts(&json, page), Err(Refusal::Address), "{page}");
        let mut asking = asking(wish("ada", &[]));
        asking.origin = page.into();
        let new = New {
            id: [1; 32],
            home: Home::Separate,
            name: String::new(),
            on_device: false,
        };
        let answer = phone.website(WebsiteAsk::SaveNow(asking, Box::new(new)));
        assert!(
            matches!(answer, Website::Refused(Refusal::Address)),
            "{page}"
        );
    }
    // A website that asks for its own passkeys hears nothing about others.
    let own = json.replace(SITE, "evil.example");
    let none = phone.accounts(&own, "https://evil.example").unwrap();
    assert!(none.is_empty());
    assert_eq!(phone.view().total, 1);
}

#[test]
fn a_website_does_not_keep_the_vault_open() {
    let mut phone = Phone::ready();
    phone.save("ada", Home::Separate, true);
    let json = entry(&[]);
    for _ in 0..5 {
        phone.time.fetch_add(11, Ordering::Relaxed);
        assert_eq!(phone.accounts(&json, PAGE).unwrap().len(), 1);
    }
    phone.time.fetch_add(11, Ordering::Relaxed);
    let (json, origin) = (json, PAGE.to_owned());
    let ask = Ask::Website(WebsiteAsk::Accounts { json, origin });
    assert!(matches!(phone.ask(ask), Effect::None));
    assert_eq!(phone.view().place, Place::Locked);
    // Nothing is asked of a vault that is locked, whoever agreed before.
    let (json, origin) = (entry(&[]), PAGE.to_owned());
    let ask = Ask::Website(WebsiteAsk::Accounts { json, origin });
    assert!(matches!(phone.ask(ask), Effect::None));
    let (json, origin) = (wish("ada", &[]), PAGE.to_owned());
    let ask = Ask::Website(WebsiteAsk::Save { json, origin });
    assert!(matches!(phone.ask(ask), Effect::None));
    let new = New {
        id: [1; 32],
        home: Home::Separate,
        name: String::new(),
        on_device: false,
    };
    let ask = WebsiteAsk::SaveNow(asking(wish("ada", &[])), Box::new(new));
    assert!(matches!(phone.ask(Ask::Website(ask)), Effect::None));
}

#[test]
fn a_website_never_hears_of_a_key_that_does_not_work() {
    let mut phone = Phone::ready();
    let login = phone.login("Made-up Identity", "ada");
    let json = wish("ada", &[]);
    // The phone has no key with that number.
    let id = phone.saving(&json).unwrap().id;
    let answer = phone.save_with(&json, id, Home::Into(login), true);
    assert!(matches!(answer, Website::Refused(Refusal::Device)));
    // It has one, and it does not sign. Then the key goes too.
    phone.chip.make(&id);
    *phone.chip.untouched.lock().unwrap() = true;
    let answer = phone.save_with(&json, id, Home::Into(login), true);
    assert!(matches!(answer, Website::Refused(Refusal::Device)));
    assert_eq!((phone.chip.count(), phone.passkeys(login).len()), (0, 0));
    *phone.chip.untouched.lock().unwrap() = false;
    // The login is gone, so it cannot be stored.
    phone.chip.make(&id);
    let answer = phone.save_with(&json, id, Home::Into(999), true);
    assert!(matches!(answer, Website::Failed));
    assert_eq!((phone.chip.count(), phone.passkeys(login).len()), (0, 0));

    phone.save("ada", Home::Into(login), true);
    let json = entry(&[]);
    let id = phone.offered(&json, "ada")[0].id;
    *phone.chip.untouched.lock().unwrap() = true;
    assert_eq!(phone.sign(&json, id).err(), Some(Refusal::Device));
    // Nobody signed in, so it was not used.
    assert_eq!(phone.offered(&json, "ada")[0].used, "Never");
    // Android can lose a key, for example when the screen lock is taken off.
    phone.chip.keys.lock().unwrap().clear();
    phone.ask(Ask::Lock);
    phone.open();
    assert!(phone.accounts(&json, PAGE).unwrap().is_empty());
    assert_eq!(phone.view().rows[0].passkeys, 1);
}

#[test]
fn the_name_that_a_person_gave_is_kept() {
    let mut phone = Phone::ready();
    let login = phone.login("Made-up Identity", "ada");
    for name in ["  My phone ", "My phone"] {
        let json = wish("ada", &[]);
        let id = phone.saving(&json).unwrap().id;
        let new = New {
            id,
            home: Home::Into(login),
            name: name.into(),
            on_device: false,
        };
        let answer = phone.website(WebsiteAsk::SaveNow(asking(json), Box::new(new)));
        assert!(matches!(answer, Website::Answer(_)));
    }
    assert_eq!(names(&phone.passkeys(login)), ["My phone", "My phone 2"]);
}

#[test]
fn passkeys_of_a_hidden_login_stay_hidden() {
    let mut phone = Phone::ready();
    let login = phone.login("Made-up Identity", "ada");
    phone.save("ada", Home::Into(login), true);
    phone.ask(Ask::Pick(login));
    phone.ask(Ask::Hide(true));
    assert!(phone.accounts(&entry(&[]), PAGE).unwrap().is_empty());
    assert_eq!(phone.view().works, (0, 0));
}

#[test]
fn how_many_work_here() {
    let mut phone = Phone::ready();
    let login = phone.login("Made-up Identity", "ada");
    assert_eq!(phone.view().works, (0, 0));
    phone.save("ada", Home::Into(login), true);
    phone.save("ada", Home::Into(login), true);
    phone.save("ada", Home::Into(login), false);
    assert_eq!(phone.view().works, (2, 1));
    let rows = phone.passkeys(login);
    let own = rows.iter().find(|row| row.name == "Made-up Phone").unwrap();
    phone.ask(Ask::Passkey(PasskeyAsk::Aside(own.id, true)));
    assert_eq!(phone.view().works, (1, 1));
    // The key of the other one is gone, for example with the screen lock.
    phone.chip.keys.lock().unwrap().clear();
    phone.ask(Ask::Lock);
    phone.open();
    assert_eq!(phone.view().works, (0, 1));
    let id = phone.view().rows[0].id;
    phone.ask(Ask::Pick(id));
    phone.ask(Ask::Hide(true));
    assert_eq!(
        phone.view().works,
        (0, 0),
        "nothing tells of a hidden login"
    );
}

#[test]
fn only_what_was_offered_signs() {
    let mut phone = Phone::ready();
    let login = phone.login("Made-up Identity", "ada");
    phone.save("ada", Home::Into(login), true);
    phone.save("ada", Home::Into(login), false);
    let json = entry(&[]);
    // One account, whatever it has.
    assert_eq!(phone.accounts(&json, PAGE).unwrap().len(), 1);
    let ids: Vec<_> = phone
        .offered(&json, "ada")
        .iter()
        .map(|row| row.id)
        .collect();
    assert_eq!(ids.len(), 2);
    phone.passkeys(login);
    phone.ask(Ask::Passkey(PasskeyAsk::Aside(ids[0], true)));
    assert_eq!(phone.sign(&json, ids[0]).err(), Some(Refusal::NotAsked));
    assert!(phone.sign(&json, ids[1]).is_ok());
    phone.ask(Ask::Pick(login));
    phone.ask(Ask::Hide(true));
    assert_eq!(phone.sign(&json, ids[1]).err(), Some(Refusal::NotAsked));
}
