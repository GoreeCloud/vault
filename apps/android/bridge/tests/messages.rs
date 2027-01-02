// SPDX-License-Identifier: GPL-3.0-only
//! Uses a vault with the messages that the Android app sends. Made-up data only.

use goreecloud_vault_app::folder::Folder;
use goreecloud_vault_app::vault::{Boot, Device, Vault};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use vault_bridge::message::{answer, look_into};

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
        let vault = vault.with_finger(boot).with_codes();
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
    assert_eq!(phone.ask(json!({"ask": "touch"}))["labsDot"], true);
    assert_eq!(phone.ask(json!({"ask": "labs-dot"}))["labsDot"], false);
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
fn a_backup_without_codes_is_brought_back() {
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
        (&shown["note"], &shown["total"], &shown["codes"]["lock"]),
        (
            &json!("Your vault is back. There were no codes in this file."),
            &json!(1),
            &json!("missing")
        )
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

#[test]
fn items_of_other_kinds_and_places() {
    let mut phone = Phone::ready("items");
    let form = phone.ask(json!({"ask": "new", "kind": "card"}));
    assert_eq!(
        (&form["page"], &form["formName"]),
        (&json!("edit"), &json!("Card"))
    );
    assert_eq!(form["private"], true);
    let number = &form["blanks"][1];
    assert_eq!(
        number,
        &json!({"label": "number", "name": "Card number", "text": "", "form": "digits", "choices": [], "secret": true})
    );
    let saved = phone.ask(json!({
        "ask": "save-item", "name": "Family card",
        "parts": [["number", "4111111111111111"], ["expires", "2028-01"]],
    }));
    assert_eq!(
        (&saved["note"], &saved["formName"]),
        (&json!("Saved."), &Value::Null)
    );
    let picked = &saved["picked"];
    assert_eq!(
        (&picked["kind"], &picked["kindName"]),
        (&json!("card"), &json!("Card"))
    );
    assert_eq!(
        picked["parts"][0],
        json!({"label": "number", "name": "Card number", "text": null, "ending": "1111"})
    );
    let part = phone.ask(json!({"ask": "show-part", "label": "number"}))["part"].clone();
    assert_eq!(part, json!({"title": "number", "text": "4111111111111111"}));
    assert_eq!(phone.ask(json!({"ask": "hide-part"}))["part"], Value::Null);

    let folder = phone.ask(json!({"ask": "new-folder", "name": "Money"}))["folders"][0].clone();
    assert_eq!(folder["name"], "Money");
    phone.ask(json!({"ask": "put-into", "folder": folder["id"], "on": true}));
    let shown = phone.ask(json!({"ask": "favorite", "on": true}));
    let row = &shown["rows"][0];
    assert_eq!(
        (&row["favorite"], &row["folders"]),
        (&json!(true), &json!([folder["id"]]))
    );
    assert_eq!(
        (&row["kind"], &row["changedAt"]),
        (&json!("card"), &json!(1_798_027_200))
    );
    assert_eq!(shown["looks"][0]["what"], "backup");

    let shown = phone.ask(json!({"ask": "hide", "on": true}));
    assert_eq!(
        (&shown["rows"], &shown["hidden"]),
        (&json!([]), &Value::Null)
    );
    let shown = phone.ask(json!({"ask": "reveal", "secret": PHRASE}));
    assert_eq!(shown["hidden"][0]["name"], "Family card");

    let what = json!({"make": "phrase", "words": 6, "capitals": false, "number": true});
    let made = phone.ask(json!({"ask": "generate", "what": what}));
    assert_eq!(
        (&made["made"]["tone"], &made["private"]),
        (&json!("good"), &json!(true))
    );
    for make in ["user-name", "network", "ssh-key", "token"] {
        phone.ask(json!({"ask": "generate", "what": {"make": make}}));
    }
    let made = phone.ask(json!({"ask": "generate", "what": {"make": "pin", "length": 6}}));
    let text = &made["made"]["text"];
    assert_eq!(
        phone.ask(json!({"ask": "copy-made"}))["copy"]["text"],
        *text
    );
    assert_eq!(phone.ask(json!({"ask": "keep-made"}))["fresh"], *text);
}

#[test]
fn an_export_is_looked_into_and_brought_in() {
    let export = include_bytes!("../../../../core/moving/tests/files/proton.json");
    let mut phone = Phone::ready("export");
    let out = look_into(&mut phone.vault, &export[..]).unwrap();
    let shown: Value = serde_json::from_slice(&out).unwrap();
    let found = &shown["found"];
    assert_eq!(
        (&shown["page"], &found["from"], &shown["total"]),
        (&json!("found"), &json!("Proton Pass"), &json!(0))
    );
    let count = |kind: &Value| kind["count"].as_u64().unwrap();
    let kinds = found["kinds"].as_array().unwrap();
    assert_eq!(kinds[0]["word"], "password");
    let all = kinds.iter().map(count).sum::<u64>();
    assert_eq!((&found["all"], &found["new"]), (&json!(all), &json!(all)));
    assert!(found["notes"][0]["title"].is_string());
    let shown = phone.ask(json!({"ask": "bring-in", "folders": true}));
    assert_eq!(
        (&shown["page"], &shown["moved"], &shown["total"]),
        (&json!("moved"), &json!(all), &json!(all))
    );
    assert_eq!(shown["found"], Value::Null);
    let shown = phone.ask(json!({"ask": "go", "page": "passwords"}));
    assert_eq!(shown["moved"], Value::Null);
}

#[test]
fn codes_of_an_export_wait_for_their_lock() {
    let export = include_bytes!("../../../../core/moving/tests/files/bitwarden.json");
    let mut phone = Phone::ready("codes-in");
    let out = look_into(&mut phone.vault, &export[..]).unwrap();
    let shown: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(shown["found"]["codes"], 1);
    let things = shown["found"]["new"].clone();
    let shown = phone.ask(json!({"ask": "bring-in", "folders": true}));
    assert_eq!(
        (&shown["page"], &shown["waiting"], &shown["total"]),
        (
            &json!("codes-first"),
            &json!({"codes": 1, "things": things}),
            &json!(0)
        )
    );
    assert_eq!(shown["private"], true);
    let shown = phone.ask(json!({"ask": "code-leave"}));
    assert_eq!(
        (&shown["page"], &shown["waiting"]),
        (&json!("found"), &Value::Null)
    );
    phone.ask(json!({"ask": "bring-in", "folders": true}));
    let shown = phone.ask(json!({"ask": "codes-open", "secret": PHRASE}));
    assert_eq!(
        (&shown["page"], &shown["moved"], &shown["movedCodes"]),
        (&json!("moved"), &things, &json!(1))
    );
    assert_eq!(shown["codes"]["rows"][0]["service"], "Home router");
    let shown = phone.ask(json!({"ask": "go", "page": "codes-in"}));
    assert_eq!(
        (&shown["page"], &shown["codesIn"]),
        (
            &json!("codes-in"),
            &json!({"moving": [], "different": [], "doubles": 0})
        )
    );
    let shown = phone.ask(json!({"ask": "codes-move-in"}));
    assert_eq!(shown["page"], "codes-in", "there is nothing to move");
}

#[test]
fn a_wifi_is_shown_to_somebody() {
    let mut phone = Phone::ready("sharing");
    phone.ask(json!({"ask": "new", "kind": "wifi"}));
    let parts = json!([["network", "Example home"], ["password", "maple7-river3"]]);
    let saved = phone.ask(json!({"ask": "save-item", "name": "Home", "parts": parts}));
    assert_eq!(saved["shared"], Value::Null);
    let shown = phone.ask(json!({"ask": "share"}));
    assert_eq!(
        (&shown["page"], &shown["private"]),
        (&json!("share"), &json!(true))
    );
    let shared = &shown["shared"];
    assert_eq!(shared["network"], "Example home");
    assert_eq!(shared["password"], "maple7-river3");
    assert_eq!(
        shared["message"],
        "Wi-Fi: Example home\nPassword: maple7-river3"
    );
    let code = shared["code"].as_array().unwrap();
    for row in code {
        let row = row.as_str().unwrap();
        assert_eq!(row.len(), code.len());
        assert!(row.chars().all(|c| matches!(c, '0' | '1')));
    }
    // The corners by which a camera finds it.
    assert!(code[0].as_str().unwrap().starts_with("11111110"));
    assert!(code[0].as_str().unwrap().ends_with("01111111"));
    let copied = phone.ask(json!({"ask": "copy-shared", "what": "both"}));
    assert_eq!(copied["copy"]["text"], shared["message"]);
    let shown = phone.ask(json!({"ask": "go", "page": "passwords"}));
    assert_eq!(shown["shared"], Value::Null);
}

#[test]
fn passkeys_of_a_login() {
    let mut phone = Phone::ready("passkeys");
    let (_, saved) = phone.add("Router");
    let one = saved["picked"]["id"].clone();
    let nothing = json!([]);
    assert_eq!(saved["picked"]["passkeys"], nothing);
    assert_eq!((&saved["loose"], &saved["same"]), (&nothing, &nothing));
    assert_eq!(saved["picked"]["hasPassword"], true);
    let shown = phone.ask(json!({"ask": "security-key", "name": "Blue key"}));
    assert_eq!(shown["tone"], "good");
    assert_eq!(shown["rows"][0]["passkeys"], 1);
    let key = shown["picked"]["passkeys"][0].clone();
    assert_eq!(
        key,
        json!({
            "id": key["id"], "name": "Blue key", "device": "", "keeper": "security-key",
            "kept": "In a security key", "state": "Needs the security key",
            "website": "router.example", "account": "Zo\u{eb} \"Z\"", "made": "Dec 23",
            "used": "Never", "ready": false, "aside": false, "number": "",
        })
    );
    let id = key["id"].clone();
    let first = |shown: &Value| shown["picked"]["passkeys"][0].clone();
    let shown = phone.ask(json!({"ask": "passkey-name", "id": id, "name": "Old key"}));
    assert_eq!(first(&shown)["name"], "Old key");
    let shown = phone.ask(json!({"ask": "passkey-device", "id": id, "name": "Desk"}));
    assert_eq!(first(&shown)["device"], "Desk");
    let shown = phone.ask(json!({"ask": "passkey-aside", "id": id, "on": true}));
    assert_eq!(first(&shown)["aside"], true);

    let (_, saved) = phone.add("Router on the tablet");
    let two = saved["picked"]["id"].clone();
    assert_eq!(saved["same"], json!([[one, two]]));
    phone.ask(json!({"ask": "pick", "id": one}));
    let shown = phone.ask(json!({"ask": "join", "id": two}));
    assert_eq!(shown["joining"]["other"], two);
    assert_eq!(shown["joining"]["lines"][0]["title"], "Password");
    let shown = phone.ask(json!({"ask": "join", "id": two}));
    assert_eq!(
        (&shown["total"], &shown["joining"]),
        (&json!(2), &Value::Null)
    );
    let other = shown["picked"]["with"][0].clone();
    assert_eq!(other["name"], "Also for Router on the tablet");
    let shown = phone.ask(json!({"ask": "belongs", "id": other["id"], "on": false}));
    assert_eq!(shown["picked"]["with"], nothing);

    phone.ask(json!({"ask": "remove"}));
    let shown = phone.ask(json!({"ask": "remove"}));
    assert_eq!(shown["loose"][0]["name"], "Old key");
    let shown = phone.ask(json!({"ask": "passkey-move", "id": id, "login": null}));
    assert_eq!((&shown["loose"], &shown["total"]), (&nothing, &json!(2)));
    let made = shown["rows"].as_array().unwrap();
    let made = made.iter().find(|row| row["passkeys"] == 0).unwrap();
    assert_eq!(made["kind"], "other");
    let own = shown["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["kind"] == "password");
    phone.ask(json!({"ask": "pick", "id": own.unwrap()["id"]}));
    phone.ask(json!({"ask": "passkey-remove", "id": id}));
    let shown = phone.ask(json!({"ask": "passkey-remove", "id": id}));
    assert_eq!(
        (&shown["note"], &shown["picked"]["passkeys"]),
        (&json!("Removed."), &nothing)
    );
}

#[test]
fn a_website_makes_a_passkey_and_uses_it() {
    let mut phone = Phone::ready("website");
    let origin = "https://id.example.org";
    let wish = json!({
        "rp": {"id": "id.example.org", "name": "Made up"},
        "user": {"id": "YWRh", "name": "ada", "displayName": ""},
        "challenge": "AAAA",
        "pubKeyCredParams": [],
    });
    let entry = json!({"rpId": "id.example.org", "challenge": "AAAA"}).to_string();
    let wish = wish.to_string();
    let asked = phone.ask(json!({"ask": "website-save", "json": wish, "origin": origin}));
    let saving = &asked["website"]["saving"];
    assert_eq!(
        (&saving["address"], &saving["account"], &saving["login"]),
        (&json!("id.example.org"), &json!("ada"), &Value::Null)
    );
    let hash = vec![5; 32];
    let saved = phone.ask(json!({
        "ask": "website-save-now", "json": wish, "origin": origin, "hash": hash,
        "id": saving["id"], "home": "separate", "name": "Made-up phone", "on_device": false,
    }));
    let answer: Value = serde_json::from_str(saved["website"]["answer"].as_str().unwrap()).unwrap();
    assert_eq!(answer["type"], "public-key");
    assert_eq!(saved["rows"][0]["passkeys"], 1);

    // It fits into that login from now on.
    let asked = phone.ask(json!({"ask": "website-save", "json": wish, "origin": origin}));
    let saving = &asked["website"]["saving"];
    let row = &saving["passkeys"][0];
    assert_eq!(
        (&saving["fits"], &row["name"]),
        (&json!(true), &json!("Made-up phone"))
    );
    let login = &saving["login"]["id"];
    for home in [json!({"login": login}), json!({"instead-of": row["id"]})] {
        let saved = phone.ask(json!({
            "ask": "website-save-now", "json": wish, "origin": origin, "hash": hash,
            "id": saving["id"], "home": home, "name": "", "on_device": false,
        }));
        assert!(saved["website"]["answer"].is_string());
    }

    let asked = phone.ask(json!({"ask": "website-accounts", "json": entry, "origin": origin}));
    let accounts = json!([{"user": [97, 100, 97], "name": "ada"}]);
    assert_eq!(asked["website"], json!({"accounts": accounts}));
    let asked = phone.ask(json!({
        "ask": "website-sign-in", "json": entry, "origin": origin, "user": [97, 100, 97],
    }));
    let offer = &asked["website"]["offer"];
    assert_eq!(offer["ready"].as_array().unwrap().len(), 2);
    let sign = |origin: &str| {
        json!({
            "ask": "website-sign-now", "json": entry, "origin": origin, "hash": hash,
            "id": offer["ready"][0]["id"],
        })
    };
    let signed = phone.ask(sign(origin));
    assert!(signed["website"]["answer"].is_string());
    let signed = phone.ask(sign("https://evil.example"));
    assert_eq!(signed["website"], json!({"refused": "SecurityError"}));
    assert_eq!(phone.ask(json!({"ask": "touch"}))["website"], "nothing");
    // There is no protected place in this test.
    let saved = phone.ask(json!({
        "ask": "website-save-now", "json": wish, "origin": origin, "hash": hash,
        "id": saving["id"], "home": "separate", "name": "", "on_device": true,
    }));
    assert_eq!(saved["website"], json!({"refused": "NotAllowedError"}));
}

fn check_in_browser(file: &std::path::Path, expected: &str) {
    let status = std::process::Command::new("node")
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../web"))
        .args(["bridge-check.mjs", expected])
        .stdin(std::fs::File::open(file).unwrap())
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn managing_one_code_needs_the_second_lock_and_fresh_confirmation() {
    let mut phone = Phone::ready("manage-code");
    let (_, saved) = phone.add("Example Mail");
    let login = saved["picked"]["id"].clone();
    let link = "otpauth://totp/Example%20Mail:ada?secret=JBSWY3DPEHPK3PXPJBSWY3DP";
    phone.ask(json!({"ask": "codes-open", "secret": PHRASE}));
    phone.ask(json!({"ask": "code-read", "text": link}));
    let kept = phone.ask(json!({"ask": "code-keep", "login": login}));
    let id = kept["codes"]["rows"][0]["id"].clone();
    phone.ask(json!({"ask": "code-leave"}));
    let detail = phone.ask(json!({"ask": "code-manage", "id": id}));
    let selected = &detail["codes"]["managed"];
    let handle = selected["handle"].clone();
    let now = selected["code"]["now"].clone();
    assert_eq!(selected["removing"], false);
    assert!(selected["code"].get("key").is_none());
    assert!(!detail.to_string().contains("JBSWY3DPEHPK3PXPJBSWY3DP"));
    let invalid = phone.ask(json!({"ask": "code-remove", "handle": handle}));
    assert_eq!(invalid["codes"]["rows"].as_array().unwrap().len(), 1);
    let saved = phone.ask(json!({"ask": "code-edit", "handle": handle, "service": "Renamed", "account": "ada", "login": null}));
    assert!(saved["codes"]["managed"].is_null());
    assert_eq!(saved["codes"]["rows"][0]["service"], "Renamed");
    assert_eq!(saved["codes"]["rows"][0]["now"], now);
    assert_eq!(saved["rows"][0]["code"], false);
    let detail = phone.ask(json!({"ask": "code-manage", "id": id}));
    let handle = detail["codes"]["managed"]["handle"].clone();
    let confirmation = phone.ask(json!({"ask": "code-prepare-remove", "handle": handle}));
    assert_eq!(confirmation["codes"]["managed"]["removing"], true);
    let confirmed = confirmation["codes"]["managed"]["handle"].clone();
    assert_ne!(confirmed, handle);
    phone.ask(json!({"ask": "lock"}));
    let open = phone.ask(json!({"ask": "unlock", "secret": PHRASE, "recovery": false}));
    assert_eq!(open["codes"]["lock"], "shut");
    let refused = phone.ask(json!({"ask": "code-remove", "handle": confirmed}));
    assert!(refused["codes"]["managed"].is_null());
    let open = phone.ask(json!({"ask": "codes-open", "secret": PHRASE}));
    assert_eq!(open["codes"]["rows"][0]["service"], "Renamed");
    let detail = phone.ask(json!({"ask": "code-manage", "id": id}));
    let handle = detail["codes"]["managed"]["handle"].clone();
    let confirmation = phone.ask(json!({"ask": "code-prepare-remove", "handle": handle}));
    let removed = phone
        .ask(json!({"ask": "code-remove", "handle": confirmation["codes"]["managed"]["handle"]}));
    assert_eq!(removed["codes"]["rows"], json!([]));
    assert_eq!(removed["rows"].as_array().unwrap().len(), 1);
}

#[test]
fn one_time_codes_have_their_own_lock() {
    let browser = std::env::var("VAULT_WEB_CHECK").as_deref() == Ok("1");
    let mut phone = Phone::ready("codes");
    let (_, saved) = phone.add("Example Mail");
    let login = saved["picked"]["id"].clone();
    if browser {
        let empty = phone.path.join("empty-codes");
        phone.ask(json!({"ask": "back-up"}));
        let result = phone.ask(json!({"ask": "pack", "path": empty}));
        assert_eq!(result["tone"], "good");
        // A new phone has a sealed codes chamber even before its first code.
        assert_eq!(std::fs::read(&empty).unwrap()[8], 2);
        check_in_browser(&empty, "paired");

        // Pack a copy of the vault by itself, as with an older backup.
        let legacy = phone.path.join("legacy");
        let folder = Folder::open(&legacy).unwrap();
        std::fs::copy(
            phone.path.join("backups/backup-1.db"),
            legacy.join("backups/backup-1.db"),
        )
        .unwrap();
        let single = phone.path.join("single");
        folder.pack(&single).unwrap();
        assert_eq!(std::fs::read(&single).unwrap()[8], 1);
        check_in_browser(&single, "single");
    }
    let link = "otpauth://totp/Example%20Mail:ada?secret=JBSWY3DPEHPK3PXPJBSWY3DP";
    assert_eq!(saved["codes"]["lock"], "shut");
    let shut = phone.ask(json!({"ask": "code-read", "text": link}));
    assert_eq!(
        (&shut["codes"]["new"], &shut["codes"]["rows"]),
        (&Value::Null, &json!([]))
    );
    let shown = phone.ask(json!({"ask": "codes-open", "secret": PHRASE}));
    assert_eq!(
        (&shown["codes"]["lock"], &shown["codes"]["finger"]),
        (&json!("open"), &json!("off"))
    );

    let shown = phone.ask(json!({"ask": "code-read", "text": link}));
    let new = &shown["codes"]["new"];
    assert_eq!(
        (&new["code"]["service"], &new["kept"]),
        (&json!("Example Mail"), &json!(false))
    );
    assert_eq!(new["code"]["until"], 1_798_027_230);
    assert_eq!(
        new["logins"][0],
        json!({
            "id": login, "name": "Example Mail", "user": "Zo\u{eb} \"Z\"", "fits": true,
        })
    );
    let shown = phone.ask(json!({"ask": "code-keep", "login": login}));
    assert_eq!(shown["codes"]["new"]["kept"], true);
    let row = &shown["codes"]["rows"][0];
    assert_eq!((&row["login"], &row["seconds"]), (&login, &json!(30)));
    assert_eq!(shown["rows"][0]["code"], true);
    let (now, id) = (row["now"].clone(), row["id"].clone());
    assert_eq!(now.as_str().unwrap().len(), 6);
    let copied = phone.ask(json!({"ask": "code-copy", "id": id}));
    assert_eq!(copied["copy"], json!({"text": now, "seconds": 30}));
    let copied = phone.ask(json!({"ask": "code-copy", "id": null}));
    assert_eq!(copied["copy"]["text"], now);
    let left = phone.ask(json!({"ask": "code-leave"}));
    assert_eq!(left["codes"]["new"], Value::Null);

    let wrong = phone.ask(json!({"ask": "code-read", "text": "WIFI:T:nopass;S:Made up;;"}));
    assert_eq!(wrong["codes"]["wrong"]["what"], "wifi");
    let typed = phone.ask(json!({
        "ask": "code-type", "service": "Club", "account": "", "key": "jbsw y3dp ehpk 3pxp",
        "digits": 8, "seconds": 60, "function": "SHA-256",
    }));
    let new = &typed["codes"]["new"]["code"];
    assert_eq!(
        (&new["seconds"], new["now"].as_str().unwrap().len()),
        (&json!(60), 8)
    );

    // The finger, with a secret that is another one than that of the vault.
    phone.ask(json!({"ask": "code-leave"}));
    let on = phone.ask(json!({"ask": "finger-on", "secret": PHRASE}));
    phone.ask(json!({"ask": "finger-sealed", "sealed": [1, 2, 3]}));
    phone.ask(json!({"ask": "lock"}));
    phone.ask(json!({"ask": "unlock", "secret": PHRASE, "recovery": false}));
    let opened = phone.ask(json!({"ask": "codes-open", "secret": PHRASE}));
    let secret = opened["sealCodes"].clone();
    assert_eq!(
        (secret.as_array().unwrap().len(), &opened["seal"]),
        (32, &Value::Null)
    );
    assert_ne!(secret, on["seal"]);
    let ready = phone.ask(json!({"ask": "codes-sealed", "sealed": [4, 5, 6]}));
    assert_eq!(
        (&ready["codes"]["finger"], &ready["codes"]["sealed"]),
        (&json!("ready"), &json!([4, 5, 6]))
    );
    phone.ask(json!({"ask": "lock"}));
    phone.ask(json!({"ask": "unlock", "secret": PHRASE, "recovery": false}));
    let opened = phone.ask(json!({"ask": "codes-with-finger", "secret": secret}));
    assert_eq!(
        (&opened["codes"]["lock"], &opened["sealCodes"]),
        (&json!("open"), &Value::Null)
    );

    let file = phone.path.join("one-file");
    phone.ask(json!({"ask": "back-up"}));
    let packed = phone.ask(json!({"ask": "pack", "path": file}));
    assert_eq!(
        (&packed["tone"], &packed["codes"]["lock"]),
        (&json!("good"), &json!("open"))
    );
    assert!(std::fs::read(&file).unwrap().starts_with(b"GCVBACK"));
    // A portable backup must bring back both chambers, not just the logins.
    let mut restored = Phone::new("packed-codes");
    let broken = restored.path.join("incomplete");
    let bytes = std::fs::read(&file).unwrap();
    // Only the synthetic export crosses this test boundary. The bridge
    // and Android app have no runtime dependency on Node or Chromium.
    if browser {
        check_in_browser(&file, "paired");
        assert_eq!(std::fs::read(&file).unwrap(), bytes);
    }
    for end in [7, 8, bytes.len() - 1] {
        std::fs::write(&broken, &bytes[..end]).unwrap();
        let refused = restored.ask(json!({"ask": "bring", "path": broken}));
        assert_eq!(refused["brought"], false);
        assert_eq!(
            refused["note"],
            "The file could not be read. Nothing was changed."
        );
        assert!(!restored.path.join("brought.db").exists());
        assert!(!restored.path.join("brought-codes.db").exists());
    }
    assert_eq!(
        restored.ask(json!({"ask": "bring", "path": file}))["brought"],
        true
    );
    let shown = restored.ask(json!({"ask": "unlock", "secret": PHRASE, "recovery": false}));
    assert_eq!(shown["note"], "Your vault is back, and so are the codes.");
    assert_eq!(shown["total"], 1);
    assert_eq!(shown["codes"]["lock"], "shut");
    assert_eq!(shown["codes"]["rows"], json!([]));
    let shown = restored.ask(json!({"ask": "codes-open", "secret": PHRASE}));
    assert_eq!(shown["codes"]["lock"], "open");
    assert_eq!(shown["codes"]["rows"].as_array().unwrap().len(), 1);
    assert_eq!(shown["codes"]["rows"][0]["login"], login);
    assert_eq!(shown["codes"]["rows"][0]["now"], now);
}

#[test]
fn incomplete_portable_backup_keeps_setup_open() {
    let mut phone = Phone::new("short-backup");
    std::fs::create_dir_all(&phone.path).unwrap();
    let file = phone.path.join("sample.bin");
    for bytes in [
        b"GCVBACK\x01".as_slice(),
        b"GCVBACK\x01\x01\x01\x01\0\0\0\0\0\0\0",
    ] {
        std::fs::write(&file, bytes).unwrap();
        let shown = phone.ask(json!({"ask": "bring", "path": file}));
        assert_eq!(shown["place"], "setting-up");
        assert_eq!(shown["brought"], false);
        assert_eq!(
            shown["note"],
            "The file could not be read. Nothing was changed."
        );
        assert!(!phone.path.join("brought.db").exists());
        assert!(!phone.path.join("brought-codes.db").exists());
    }
}

#[test]
fn a_login_has_fields_that_a_person_named() {
    let mut phone = Phone::ready("own");
    phone.add("School portal");
    let shown = phone.ask(json!({"ask": "edit", "existing": true}));
    assert_eq!(shown["own"], json!([]));
    let own = json!([
        {"name": "Student number", "text": "000-123", "covered": false},
        {"name": "PIN", "text": "0\n0", "covered": true},
    ]);
    let save = |own: Option<&Value>| {
        let mut save = json!({
            "ask": "save", "name": "School portal", "user": "", "site": "", "note": "",
        });
        if let Some(own) = own {
            save["own"] = own.clone();
        }
        save
    };
    let saved = phone.ask(save(Some(&own)));
    assert_eq!(
        (&saved["note"], &saved["own"]),
        (&json!("Saved."), &json!([]))
    );
    // Nothing that is covered is told before somebody asks for it.
    let expected = json!([
        {"label": "own-0", "name": "Student number", "text": "000-123", "ending": null},
        {"label": "own-1", "name": "PIN", "text": null, "ending": null},
    ]);
    assert_eq!(saved["picked"]["own"], expected);
    let open = phone.ask(json!({"ask": "show-part", "label": "own-1"}));
    assert_eq!(open["part"]["text"], "0\n0");

    let shown = phone.ask(json!({"ask": "edit", "existing": true}));
    assert_eq!(shown["own"], own);
    let saved = phone.ask(save(None));
    assert_eq!(saved["picked"]["own"], expected);
    phone.ask(json!({"ask": "edit", "existing": true}));
    let twice = json!([
        {"name": "PIN", "text": "", "covered": true},
        {"name": "Pin", "text": "", "covered": true},
    ]);
    let shown = phone.ask(save(Some(&twice)));
    assert_eq!(
        (&shown["tone"], &shown["page"]),
        (&json!("bad"), &json!("edit"))
    );
    phone.ask(json!({"ask": "edit", "existing": true}));
    let saved = phone.ask(save(Some(&json!([]))));
    assert_eq!(saved["picked"]["own"], json!([]));
}
