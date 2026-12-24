// SPDX-License-Identifier: GPL-3.0-only
//! Uses a vault with the messages that the Android app sends. Made-up data only.

use goreecloud_vault_app::folder::Folder;
use goreecloud_vault_app::vault::{Boot, Device, Vault};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use vault_bridge::message::answer;

const PHRASE: &str = "made-up words for a test";

struct Phone {
    path: PathBuf,
    time: Arc<AtomicU64>,
    vault: Vault,
}

impl Drop for Phone {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

impl Phone {
    fn new(name: &str) -> Self {
        let name = format!("vault-bridge-{name}-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let time = Arc::new(AtomicU64::new(1_798_027_200));
        let clock = time.clone();
        let clock = Arc::new(move || clock.load(Ordering::Relaxed));
        let up = time.clone();
        let boot = Boot {
            count: 1,
            up: Arc::new(move || up.load(Ordering::Relaxed)),
        };
        let vault = Vault::new(Folder::open(&path).unwrap(), clock, Device::Phone);
        let vault = vault.with_finger(boot);
        Self { path, time, vault }
    }

    fn ask(&mut self, message: Value) -> Value {
        let out = answer(&mut self.vault, message.to_string().as_bytes()).unwrap();
        serde_json::from_slice(&out).unwrap()
    }

    fn ready(name: &str) -> Self {
        let mut phone = Self::new(name);
        let shown = phone.ask(json!({"ask": "choose", "secret": PHRASE}));
        let groups = shown["groups"].as_array().unwrap();
        assert_eq!((groups.len(), &shown["step"]), (8, &json!(2)));
        let groups: Vec<_> = groups.iter().map(|g| g.as_str().unwrap()).collect();
        let key = groups.join("-");
        assert_eq!(
            phone.ask(json!({"ask": "wrote-it-down"}))["groups"],
            json!([])
        );
        let half = phone.ask(json!({"ask": "typed", "secret": key[..9].to_lowercase()}));
        assert_eq!(half["note"], "Right so far, 2 of 8 groups.");
        let shown = phone.ask(json!({"ask": "confirm", "secret": key}));
        assert_eq!(
            (&shown["place"], &shown["tone"]),
            (&json!("locked"), &json!("good"))
        );
        let shown = phone.ask(json!({"ask": "unlock", "secret": PHRASE, "recovery": false}));
        assert_eq!(
            (&shown["place"], &shown["page"]),
            (&json!("open"), &json!("passwords"))
        );
        phone
    }

    fn add(&mut self, name: &str) -> (Value, Value) {
        let made = self.ask(json!({"ask": "edit", "existing": false}));
        let saved = self.ask(json!({
            "ask": "save", "name": name, "user": "Zo\u{eb} \"Z\"", "site": "router.example", "note": "\\",
        }));
        assert_eq!(saved["note"], "Saved.");
        (made["fresh"].clone(), saved)
    }
}

#[test]
fn a_whole_day_with_messages() {
    let mut phone = Phone::ready("day");
    let (made, saved) = phone.add("Home router");
    let picked = &saved["picked"];
    assert_eq!(
        (&picked["user"], &picked["note"]),
        (&json!("Zo\u{eb} \"Z\""), &json!("\\"))
    );
    assert_eq!(
        (&saved["password"], &saved["fresh"], &saved["copy"]),
        (&Value::Null, &Value::Null, &Value::Null)
    );
    assert_eq!(
        phone.ask(json!({"ask": "show", "on": true}))["password"],
        made
    );
    let copied = phone.ask(json!({"ask": "copy-from", "id": saved["rows"][0]["id"]}));
    assert_eq!(copied["copy"], json!({"text": made, "seconds": 30}));
    assert_eq!(
        phone.ask(json!({"ask": "copy-user"}))["copy"]["text"],
        "Zo\u{eb} \"Z\""
    );
    assert_eq!(
        phone.ask(json!({"ask": "search", "text": "nothing"}))["rows"],
        json!([])
    );
    assert_eq!(phone.ask(json!({"ask": "search", "text": ""}))["total"], 1);
    phone.ask(json!({"ask": "edit", "existing": false}));
    let only =
        json!({"ask": "make", "length": 12, "letters": false, "digits": true, "symbols": false});
    let fresh = phone.ask(only)["fresh"].as_str().unwrap().to_owned();
    assert!(fresh.len() == 12 && fresh.bytes().all(|c| c.is_ascii_digit()));
    for page in ["backups", "settings", "screenshots", "passwords"] {
        assert_eq!(phone.ask(json!({"ask": "go", "page": page}))["page"], page);
    }
    let shown = phone.ask(json!({"ask": "back-up"}));
    assert_eq!(shown["backups"][0]["title"], "Backup 1");
    assert_eq!(phone.ask(json!({"ask": "lock-after"}))["lockAfter"], 5);
    assert_eq!(phone.ask(json!({"ask": "clear-after"}))["clearAfter"], 60);
    assert_eq!(phone.ask(json!({"ask": "appearance"}))["dark"], true);
    assert_eq!(
        phone.ask(json!({"ask": "recents"}))["hiddenInRecents"],
        false
    );
    phone.ask(json!({"ask": "remove"}));
    assert_eq!(phone.ask(json!({"ask": "remove"}))["total"], 0);
    assert_eq!(phone.ask(json!({"ask": "lock"}))["place"], "locked");
}

#[test]
fn android_is_told_when_pictures_are_not_allowed() {
    let mut phone = Phone::ready("pictures");
    phone.add("Home router");
    let all = |choice| json!({"ask": "screenshots", "choice": choice});
    let secrets = |choice| json!({"ask": "secret-screenshots", "choice": choice});
    assert_eq!(phone.ask(json!({"ask": "touch"}))["private"], true);
    assert_eq!(phone.ask(all("until-locked"))["private"], false);
    assert_eq!(
        phone.ask(json!({"ask": "show", "on": true}))["private"],
        true
    );
    assert_eq!(phone.ask(secrets("always"))["private"], false);
    assert_eq!(phone.ask(all("block"))["private"], true);
    phone.ask(all("until-locked"));
    let shown = phone.ask(json!({"ask": "lock"}));
    assert_eq!(
        (&shown["screenshots"], &shown["private"]),
        (&json!("block"), &json!(true))
    );
}

#[test]
fn time_passes_only_in_the_answer_to_a_tick() {
    let mut phone = Phone::ready("time");
    phone.time.fetch_add(59, Ordering::Relaxed);
    assert_eq!(phone.ask(json!({"ask": "tick"}))["place"], "open");
    phone.time.fetch_add(1, Ordering::Relaxed);
    assert_eq!(phone.ask(json!({"ask": "tick"}))["place"], "locked");
}

#[test]
fn a_message_that_nobody_understands_changes_nothing() {
    let mut phone = Phone::ready("strange");
    for text in [
        "",
        "{}",
        "[]",
        "\"lock\"",
        r#"{"ask":"open-sesame"}"#,
        r#"{"ask":"unlock","secret":"made-up"}"#,
        r#"{"ask":"lock","now":true}"#,
        r#"{"ask":"pick","id":-1}"#,
        r#"{"ask":"go","page":"edit"}"#,
        "{\"ask\":\"search\",\"text\":\"\u{0}\"}",
    ] {
        let error = answer(&mut phone.vault, text.as_bytes()).unwrap_err();
        assert!(!error.contains("made-up") && !error.contains("sesame"));
    }
    assert_eq!(phone.ask(json!({"ask": "tick"}))["place"], "open");
}

#[test]
fn a_backup_is_brought_back() {
    let mut old = Phone::ready("old");
    old.add("Home router");
    old.ask(json!({"ask": "back-up"}));
    let path = old.path.join("backups/backup-1.db");
    let mut new = Phone::new("new");
    assert_eq!(
        new.ask(json!({"ask": "bring", "path": path}))["brought"],
        true
    );
    assert_eq!(
        new.ask(json!({"ask": "back-a-step"}))["place"],
        "setting-up"
    );
    new.ask(json!({"ask": "bring", "path": path}));
    let shown = new.ask(json!({"ask": "unlock", "secret": PHRASE, "recovery": false}));
    assert_eq!(
        (&shown["note"], &shown["total"]),
        (&json!("Your vault is back."), &json!(1))
    );
}

#[test]
fn a_finger_is_turned_on_and_opens_it() {
    let mut phone = Phone::ready("finger");
    let none = |shown: &Value| (shown["sealed"].clone(), shown["seal"].clone());
    let shown = phone.ask(json!({"ask": "go", "page": "settings"}));
    assert_eq!(shown["finger"], "off");
    assert_eq!(none(&shown), (Value::Null, Value::Null));
    let given = phone.ask(json!({"ask": "finger-on", "secret": PHRASE}));
    let kept = given["seal"].clone();
    assert_eq!(kept.as_array().unwrap().len(), 32);
    let shown = phone.ask(json!({"ask": "finger-sealed", "sealed": [1, 2, 255]}));
    assert_eq!(
        (&shown["finger"], &shown["tone"]),
        (&json!("ready"), &json!("good"))
    );
    assert_eq!(none(&shown), (json!([1, 2, 255]), Value::Null));
    phone.ask(json!({"ask": "lock"}));
    let shown = phone.ask(json!({"ask": "finger-open", "secret": kept}));
    assert_eq!(shown["place"], "open");
    phone.ask(json!({"ask": "lock"}));
    phone.time.fetch_add(3 * 24 * 60 * 60, Ordering::Relaxed);
    let shown = phone.ask(json!({"ask": "tick"}));
    assert_eq!(shown["finger"], "passphrase-first");
    // What Android sealed is not even told then.
    assert_eq!(none(&shown), (Value::Null, Value::Null));
    let shown = phone.ask(json!({"ask": "finger-off", "changed": true}));
    assert_eq!(shown["finger"], "off");
}
