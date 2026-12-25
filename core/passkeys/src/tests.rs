// SPDX-License-Identifier: GPL-3.0-only

use base64ct::{Base64UrlUnpadded, Encoding};
use p256::ecdsa::signature::{Signer, Verifier};
use p256::ecdsa::{Signature, SigningKey, VerifyingKey};
use p256::pkcs8::DecodePublicKey;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::*;

const CHECKED: Truth = Truth {
    checked: true,
    copied: false,
};
const PAGE: Page = Page::Text(b"what the browser says");

fn text(bytes: &[u8]) -> String {
    Base64UrlUnpadded::encode_string(bytes)
}

fn bytes(value: &Value) -> Vec<u8> {
    Base64UrlUnpadded::decode_vec(value.as_str().unwrap()).unwrap()
}

/// What a website sends when somebody adds a passkey.
fn wish() -> Value {
    json!({
        "rp": {"id": "example.org", "name": "Example"},
        "user": {"id": text(b"user 1"), "name": "ada", "displayName": "Ada Example"},
        "challenge": text(&[7; 32]),
        "pubKeyCredParams": [{"type": "public-key", "alg": -8}, {"type": "public-key", "alg": -7}],
    })
}

fn entry() -> Value {
    json!({"rpId": "example.org", "challenge": text(&[8; 32])})
}

fn change(mut value: Value, at: &str, to: Value) -> Value {
    let (above, name) = at.rsplit_once('/').unwrap();
    value.pointer_mut(above).unwrap()[name] = to;
    value
}

fn making(value: &Value) -> Result<Making, Refusal> {
    Making::read(&value.to_string(), "www.example.org")
}

fn signing(value: &Value) -> Result<SigningIn, Refusal> {
    SigningIn::read(&value.to_string(), "www.example.org")
}

fn made() -> (Passkey, Value) {
    let asked = making(&wish()).ok().unwrap();
    let (passkey, answer) = make(&asked, [], CHECKED, PAGE, 5).ok().unwrap();
    (passkey, serde_json::from_str(&answer).unwrap())
}

fn sample() -> Passkey {
    Passkey {
        id: vec![9, 8],
        address: "a.example".into(),
        user: vec![7],
        account: "ada".into(),
        shown: "Ada".into(),
        name: "A".into(),
        made: 258,
        key: Zeroizing::new([1; 32]),
    }
}

#[test]
fn a_website_gets_what_it_needs() {
    let (passkey, answer) = made();
    assert_eq!(answer["type"], "public-key");
    assert_eq!(answer["id"], answer["rawId"]);
    assert_eq!(bytes(&answer["id"]), passkey.id());
    assert_eq!(passkey.id().len(), 32);
    assert_eq!(answer["clientExtensionResults"], json!({}));
    let response = &answer["response"];
    assert_eq!(bytes(&response["clientDataJSON"]), b"what the browser says");
    let about = bytes(&response["authenticatorData"]);
    assert_eq!(about[..32], Sha256::digest(b"example.org")[..]);
    // There, checked, can be copied, a key follows.
    assert_eq!(about[32..37], [0x4d, 0, 0, 0, 0]);
    assert_eq!(about[37..55], [[0; 16].as_slice(), &[0, 32]].concat());
    assert_eq!(&about[55..87], passkey.id());
    assert!(bytes(&response["attestationObject"]).ends_with(&about));
    // The key is there twice, in two forms. Both have to be the same one.
    let der = bytes(&response["publicKey"]);
    let (x, y) = der[der.len() - 64..].split_at(32);
    let start: String = about[87..97].iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(start, "a5010203262001215820");
    assert_eq!(about[97..], [x, &[0x22, 0x58, 32], y].concat());

    assert_eq!(passkey.address(), "example.org");
    assert_eq!(passkey.account(), "ada");
    assert_eq!(passkey.shown(), "Ada Example");
    assert_eq!(passkey.name(), "example.org");
    assert_eq!(passkey.made(), 5);

    let asked = signing(&entry()).ok().unwrap();
    let signed = sign(&asked, &passkey, CHECKED, PAGE).ok().unwrap();
    let signed: Value = serde_json::from_str(&signed).unwrap();
    assert_eq!(signed["id"], answer["id"]);
    assert_eq!(bytes(&signed["response"]["userHandle"]), b"user 1");
    let about = bytes(&signed["response"]["authenticatorData"]);
    assert_eq!(about.len(), 37);
    assert_eq!(about[32..], [0x0d, 0, 0, 0, 0]);
    let key = VerifyingKey::from_public_key_der(&bytes(&response["publicKey"])).unwrap();
    let signature = Signature::from_der(&bytes(&signed["response"]["signature"])).unwrap();
    let hash = Sha256::digest(b"what the browser says");
    let message = [&about[..], &hash[..]].concat();
    assert!(key.verify(&message, &signature).is_ok());

    // It is the same whether the browser gives the text or only its hash.
    let page = Page::Hash(hash.into());
    let other = sign(&asked, &passkey, CHECKED, page).ok().unwrap();
    let other: Value = serde_json::from_str(&other).unwrap();
    let signature = Signature::from_der(&bytes(&other["response"]["signature"])).unwrap();
    assert!(key.verify(&message, &signature).is_ok());
    assert_eq!(other["response"]["clientDataJSON"], "");
}

#[test]
fn no_answer_holds_the_private_key() {
    let asked = making(&wish()).ok().unwrap();
    let (passkey, answer) = make(&asked, [], CHECKED, PAGE, 5).ok().unwrap();
    let asked = signing(&entry()).ok().unwrap();
    let signed = sign(&asked, &passkey, CHECKED, PAGE).ok().unwrap();
    for answer in [answer, signed] {
        let value: Value = serde_json::from_str(&answer).unwrap();
        for (name, part) in value["response"].as_object().unwrap() {
            if part.is_string() {
                let part = bytes(part);
                let found = part.windows(32).any(|part| part == &passkey.key[..]);
                assert!(!found, "{name}");
            }
        }
    }
}

#[test]
fn every_passkey_is_new() {
    let (one, two) = (made().0, made().0);
    assert!(one.id() != two.id());
    assert!(one.key != two.key);
}

#[test]
fn tells_the_truth_about_the_person_and_copies() {
    for (checked, copied, more) in [
        (false, false, 0),
        (true, false, 4),
        (false, true, 0x10),
        (true, true, 0x14),
    ] {
        let truth = Truth { checked, copied };
        let asked = making(&wish()).ok().unwrap();
        let (passkey, answer) = make(&asked, [], truth, PAGE, 5).ok().unwrap();
        let answer: Value = serde_json::from_str(&answer).unwrap();
        let about = bytes(&answer["response"]["authenticatorData"]);
        assert_eq!(about[32], 0x49 | more);
        let asked = signing(&entry()).ok().unwrap();
        let answer = sign(&asked, &passkey, truth, PAGE).ok().unwrap();
        let answer: Value = serde_json::from_str(&answer).unwrap();
        let about = bytes(&answer["response"]["authenticatorData"]);
        assert_eq!(about[32], 0x09 | more);
    }
}

#[test]
fn a_person_who_was_not_checked_is_not_enough_where_it_is_required() {
    let truth = Truth {
        checked: false,
        copied: false,
    };
    let (passkey, _) = made();
    for (word, refused) in [("required", true), ("preferred", false), ("new", false)] {
        let wishes = json!({"userVerification": word});
        let asked = change(wish(), "/authenticatorSelection", wishes);
        let asked = making(&asked).ok().unwrap();
        let answer = make(&asked, [], truth, PAGE, 5).err();
        assert_eq!(answer, refused.then_some(Refusal::NotChecked), "{word}");
        assert!(make(&asked, [], CHECKED, PAGE, 5).is_ok());
        let asked = signing(&change(entry(), "/userVerification", word.into()));
        let asked = asked.ok().unwrap();
        let answer = sign(&asked, &passkey, truth, PAGE).err();
        assert_eq!(answer, refused.then_some(Refusal::NotChecked), "{word}");
        assert!(sign(&asked, &passkey, CHECKED, PAGE).is_ok());
    }
}

fn has(passkey: &Passkey) -> (&str, &[u8]) {
    (passkey.address(), passkey.id())
}

#[test]
fn one_account_gets_one_passkey_if_the_website_wants_that() {
    let (passkey, answer) = made();
    let known = json!([{"type": "public-key", "id": answer["id"]}]);
    let asked = making(&change(wish(), "/excludeCredentials", known.clone()));
    let asked = asked.ok().unwrap();
    let second = make(&asked, [has(&sample()), has(&passkey)], CHECKED, PAGE, 5);
    assert_eq!(second.err(), Some(Refusal::Exists));
    assert!(make(&asked, [has(&sample())], CHECKED, PAGE, 5).is_ok());
    // Another website cannot find out that way which passkeys there are.
    let mut elsewhere = passkey.clone();
    elsewhere.address = "other.example".into();
    assert!(make(&asked, [has(&elsewhere)], CHECKED, PAGE, 5).is_ok());
    // Other kinds of things do not count.
    let kind = json!([{"type": "password", "id": answer["id"]}]);
    let asked = making(&change(wish(), "/excludeCredentials", kind))
        .ok()
        .unwrap();
    assert!(make(&asked, [has(&passkey)], CHECKED, PAGE, 5).is_ok());
}

#[test]
fn a_passkey_answers_only_its_own_website() {
    let (passkey, answer) = made();
    let try_it = |value: &Value, page: &str| {
        let asked = SigningIn::read(&value.to_string(), page)?;
        assert_eq!(
            asked.wants(&passkey),
            sign(&asked, &passkey, CHECKED, PAGE).is_ok()
        );
        sign(&asked, &passkey, CHECKED, PAGE)
    };
    assert!(try_it(&entry(), "example.org").is_ok());
    assert!(try_it(&entry(), "a.b.example.org").is_ok());
    for page in ["www.example.org", "example.com", "org.example"] {
        let own = change(entry(), "/rpId", page.into());
        assert_eq!(
            try_it(&own, page).err(),
            Some(Refusal::OtherWebsite),
            "{page}"
        );
    }
    let wanted = |id: Value, kind: &str| {
        change(
            entry(),
            "/allowCredentials",
            json!([{"type": kind, "id": id}]),
        )
    };
    let own = wanted(answer["id"].clone(), "public-key");
    assert!(try_it(&own, "example.org").is_ok());
    let other = wanted(text(&[1; 32]).into(), "public-key");
    assert_eq!(try_it(&other, "example.org").err(), Some(Refusal::NotAsked));
    let kind = wanted(answer["id"].clone(), "password");
    assert_eq!(try_it(&kind, "example.org").err(), Some(Refusal::NotAsked));
}

#[test]
fn a_page_names_only_its_own_address() {
    let read = |named: Option<&str>, page: &str| {
        let mut value = entry();
        match named {
            Some(named) => value["rpId"] = named.into(),
            None => drop(value.as_object_mut().unwrap().remove("rpId")),
        }
        let mut other = wish();
        match named {
            Some(named) => other["rp"]["id"] = named.into(),
            None => drop(other["rp"].as_object_mut().unwrap().remove("id")),
        }
        let one = SigningIn::read(&value.to_string(), page).map(|a| a.address().to_owned());
        let two = Making::read(&other.to_string(), page).map(|a| a.address().to_owned());
        assert_eq!(one, two);
        one
    };
    let good = |text: &str| Ok(text.to_owned());
    assert_eq!(read(None, "www.example.org"), good("www.example.org"));
    assert_eq!(
        read(Some("example.org"), "example.org"),
        good("example.org")
    );
    assert_eq!(
        read(Some("example.org"), "a.example.org"),
        good("example.org")
    );
    assert_eq!(read(None, "localhost"), good("localhost"));
    for (named, page) in [
        ("example.org", "badexample.org"),
        ("example.org", "example.org.evil.example"),
        ("www.example.org", "example.org"),
        ("other.example", "example.org"),
        ("org", "example.org"),
        ("", "example.org"),
        (".example.org", "www.example.org"),
        ("Example.org", "example.org"),
        ("example.org.", "example.org."),
        ("https://example.org", "example.org"),
        ("example.org:443", "example.org"),
        ("1.2.3.4", "1.2.3.4"),
        ("[::1]", "[::1]"),
        ("example.org", "https://a.example.org"),
        ("example.org", "A.example.org"),
        ("ex\u{e4}mple.org", "ex\u{e4}mple.org"),
        ("-a.example", "-a.example"),
        ("a-.example", "a-.example"),
        ("a..example", "a..example"),
    ] {
        assert_eq!(
            read(Some(named), page),
            Err(Refusal::Address),
            "{named} {page}"
        );
    }
    let (label, long) = ("a".repeat(63), "a".repeat(64));
    assert!(is_address(&format!("{label}.example")));
    assert!(!is_address(&format!("{long}.example")));
    let whole = format!("{label}.{label}.{label}.{}", "b".repeat(61));
    assert_eq!(whole.len(), 253);
    assert!(is_address(&whole));
    assert!(!is_address(&format!("{whole}b")));
}

#[test]
fn makes_only_a_kind_of_key_that_it_can() {
    let kinds = |kinds: Value| making(&change(wish(), "/pubKeyCredParams", kinds)).err();
    assert_eq!(kinds(json!([])), None);
    let only = json!([{"type": "public-key", "alg": -257}]);
    assert_eq!(kinds(only), Some(Refusal::Algorithm));
    let foreign = json!([{"type": "other", "alg": -7}]);
    assert_eq!(kinds(foreign), Some(Refusal::Algorithm));
}

#[test]
fn passes_over_what_it_does_not_know() {
    let mut value = wish();
    value["attestation"] = "direct".into();
    value["hints"] = json!(["client-device"]);
    value["excludeCredentials"] = Value::Null;
    value["authenticatorSelection"] = Value::Null;
    value["extensions"] = json!({"prf": {}, "credProps": true});
    let asked = making(&value).ok().unwrap();
    let (_, answer) = make(&asked, [], CHECKED, PAGE, 5).ok().unwrap();
    let answer: Value = serde_json::from_str(&answer).unwrap();
    let results = json!({"credProps": {"rk": true}});
    assert_eq!(answer["clientExtensionResults"], results);
}

#[test]
fn refuses_what_is_unclear() {
    let unclear =
        |value: &Value| assert_eq!(making(value).err(), Some(Refusal::Unclear), "{value}");
    for (at, to) in [
        ("/challenge", json!("")),
        ("/challenge", json!("a+b/")),
        ("/challenge", json!("YWI=")),
        ("/challenge", json!(5)),
        ("/rp", json!("example.org")),
        ("/user/id", json!("")),
        ("/user/id", json!(text(&[1; 65]))),
        ("/user/name", Value::Null),
        ("/pubKeyCredParams", Value::Null),
        ("/excludeCredentials", json!([{"type": "public-key"}])),
        (
            "/excludeCredentials",
            json!([{"type": "public-key", "id": ""}]),
        ),
        (
            "/excludeCredentials",
            json!([{"type": "public-key", "id": text(&[1; 1024])}]),
        ),
        ("/more", json!("a".repeat(256 * 1024))),
    ] {
        unclear(&change(wish(), at, to));
    }
    assert!(making(&change(wish(), "/user/id", json!(text(&[1; 64])))).is_ok());
    let longest = json!([{"type": "public-key", "id": text(&[1; 1023])}]);
    assert!(making(&change(wish(), "/excludeCredentials", longest)).is_ok());
    for json in ["", "{", "[]", "null", "{}{}"] {
        assert_eq!(
            Making::read(json, "a.example").err(),
            Some(Refusal::Unclear)
        );
        assert_eq!(
            SigningIn::read(json, "a.example").err(),
            Some(Refusal::Unclear)
        );
    }
    // The same word twice could mean one thing here and another one elsewhere.
    let twice = r#"{"challenge": "YQ", "rpId": "a.example", "rpId": "b.example"}"#;
    assert_eq!(
        SigningIn::read(twice, "a.example").err(),
        Some(Refusal::Unclear)
    );
}

#[test]
fn names_from_a_website_cannot_hide_anything() {
    let named = |name: &str| {
        let asked = making(&change(wish(), "/user/name", name.into()))
            .ok()
            .unwrap();
        assert!(
            Passkey::from_bytes(
                &make(&asked, [], CHECKED, PAGE, 5)
                    .ok()
                    .unwrap()
                    .0
                    .to_bytes()
            )
            .is_ok()
        );
        asked.account().to_owned()
    };
    assert_eq!(named(" a\u{202e}d\na\0\u{200b} "), "ada");
    assert_eq!(named(""), "");
    assert_eq!(named(&"x".repeat(300)), "x".repeat(200));
    assert_eq!(named(&"\u{e4}".repeat(150)).len(), 200);
    assert_eq!(
        named("Gr\u{f6}\u{df}e \u{65e5}\u{672c}"),
        "Gr\u{f6}\u{df}e \u{65e5}\u{672c}"
    );
}

#[test]
fn a_person_can_rename_it() {
    let mut passkey = sample();
    assert!(passkey.rename("My bank"));
    assert_eq!(passkey.name(), "My bank");
    for bad in ["", " ", "a\nb", "a\u{202e}", &"x".repeat(201)] {
        assert!(!passkey.rename(bad));
    }
    assert_eq!(passkey.name(), "My bank");
    assert!(passkey.rename(&"x".repeat(200)));
}

#[test]
fn bytes_are_as_documented() {
    let bytes = sample().to_bytes();
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    assert!(
        include_str!("../../../docs/PASSKEYS.md").contains(&hex),
        "{hex}"
    );
    assert_eq!(bytes.len(), bytes.capacity());
    assert!(Passkey::from_bytes(&bytes).ok().unwrap() == sample());
    let made = made().0;
    assert!(Passkey::from_bytes(&made.to_bytes()).ok().unwrap() == made);
}

#[test]
fn refuses_every_other_bytes() {
    let bytes = sample().to_bytes();
    for end in 0..bytes.len() {
        let cut = Passkey::from_bytes(&bytes[..end]);
        assert_eq!(cut.err(), Some(Unreadable::Damaged));
    }
    let mut longer = bytes.to_vec();
    longer.push(0);
    assert_eq!(
        Passkey::from_bytes(&longer).err(),
        Some(Unreadable::Damaged)
    );
    for (version, what) in [(0, Unreadable::Damaged), (2, Unreadable::Newer)] {
        let mut other = bytes.to_vec();
        other[4] = version;
        assert_eq!(Passkey::from_bytes(&other).err(), Some(what));
    }
    // Whatever is accepted is stored in exactly one way.
    for at in 0..bytes.len() {
        for bit in 0..8 {
            let mut other = bytes.to_vec();
            other[at] ^= 1 << bit;
            if let Ok(passkey) = Passkey::from_bytes(&other) {
                assert_eq!(*passkey.to_bytes(), other);
                assert!(passkey != sample());
            }
        }
    }
    let refused = |change: fn(&mut Passkey)| {
        let mut passkey = sample();
        change(&mut passkey);
        let read = Passkey::from_bytes(&passkey.to_bytes());
        assert_eq!(read.err(), Some(Unreadable::Damaged));
    };
    refused(|p| p.id.clear());
    refused(|p| p.id = vec![1; 1024]);
    refused(|p| p.user.clear());
    refused(|p| p.user = vec![1; 65]);
    refused(|p| p.address = "A.example".into());
    refused(|p| p.account = "a\n".into());
    refused(|p| p.shown = "x".repeat(201));
    refused(|p| p.name = " ".into());
    refused(|p| p.name = "a\u{200b}".into());
    // Neither is a private key of this curve.
    refused(|p| p.key.fill(0));
    refused(|p| p.key.fill(255));
}

#[test]
fn every_refusal_has_a_name_that_websites_know() {
    let names = [
        (Refusal::Unclear, "EncodingError"),
        (Refusal::Address, "SecurityError"),
        (Refusal::Algorithm, "NotSupportedError"),
        (Refusal::Exists, "InvalidStateError"),
        (Refusal::OtherWebsite, "SecurityError"),
        (Refusal::NotAsked, "NotAllowedError"),
        (Refusal::NotChecked, "NotAllowedError"),
        (Refusal::NoRandomness, "UnknownError"),
    ];
    for (refusal, name) in names {
        assert_eq!(refusal.website_name(), name);
    }
}

/// Plays the protected place of a device.
struct Chip {
    key: SigningKey,
    /// What it does wrong.
    fault: u8,
}

impl DeviceKey for Chip {
    fn public(&self) -> [u8; 65] {
        let point = self.key.verifying_key().to_sec1_point(false);
        let mut point: [u8; 65] = point.as_bytes().try_into().unwrap();
        if self.fault == 1 {
            point[64] ^= 1;
        }
        point
    }

    fn sign(&self, message: &[u8]) -> Option<Vec<u8>> {
        let message = match self.fault {
            2 => b"something else",
            _ => message,
        };
        let signature: Signature = self.key.sign(message);
        match self.fault {
            3 => None,
            4 => Some(vec![0x30, 0]),
            _ => Some(signature.to_der().as_bytes().to_vec()),
        }
    }
}

fn chip(number: u8, fault: u8) -> Chip {
    let key = SigningKey::from_slice(&[number; 32]).unwrap();
    Chip { key, fault }
}

#[test]
fn a_key_that_belongs_to_a_device() {
    let copied = Truth {
        checked: true,
        copied: true,
    };
    let asked = making(&wish()).ok().unwrap();
    let chip_one = chip(1, 0);
    let (passkey, answer) = make_on_device(&asked, [], copied, PAGE, [9; 32], &chip_one)
        .ok()
        .unwrap();
    let answer: Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(
        (bytes(&answer["id"]), &passkey.id),
        (vec![9; 32], &vec![9; 32])
    );
    assert_eq!(
        (&*passkey.address, &*passkey.account),
        ("example.org", "ada")
    );
    assert_eq!(
        (&passkey.user[..], &*passkey.shown),
        (&b"user 1"[..], "Ada Example")
    );
    // There, checked, a key follows. It cannot be copied, whoever says so.
    let about = bytes(&answer["response"]["authenticatorData"]);
    assert_eq!(about[32], 0x45);
    let der = bytes(&answer["response"]["publicKey"]);
    assert_eq!(der[der.len() - 65..], chip_one.public());

    let asked = signing(&entry()).ok().unwrap();
    let answer = sign_on_device(&asked, &passkey, copied, PAGE, &chip_one);
    let answer: Value = serde_json::from_str(&answer.ok().unwrap()).unwrap();
    assert_eq!(bytes(&answer["response"]["userHandle"]), b"user 1");
    let about = bytes(&answer["response"]["authenticatorData"]);
    assert_eq!(about[32], 0x05);
    let hash = Sha256::digest(b"what the browser says");
    let signature = Signature::from_der(&bytes(&answer["response"]["signature"])).unwrap();
    let key = VerifyingKey::from_public_key_der(&der).unwrap();
    assert!(
        key.verify(&[&about[..], &hash[..]].concat(), &signature)
            .is_ok()
    );

    // What the device does wrong never reaches the website.
    // It never hears of a key that does not work, either.
    let new = making(&wish()).ok().unwrap();
    for fault in 1..=4 {
        let answer = sign_on_device(&asked, &passkey, copied, PAGE, &chip(1, fault));
        assert_eq!(answer.err(), Some(Refusal::Device), "{fault}");
        let made = make_on_device(&new, [], copied, PAGE, [9; 32], &chip(1, fault));
        assert_eq!(made.err(), Some(Refusal::Device), "{fault}");
    }
    assert_eq!(Refusal::Device.website_name(), "NotAllowedError");
}

#[test]
fn a_key_that_belongs_to_a_device_has_the_same_rules() {
    let unchecked = Truth {
        checked: false,
        copied: false,
    };
    let chip = chip(1, 0);
    let made = |asked: &Making, have: &[(&str, &[u8])], truth| {
        make_on_device(asked, have.iter().copied(), truth, PAGE, [9; 32], &chip)
    };
    // The website knows two passkeys of this account.
    let (here, away) = ([1; 32], [2; 32]);
    let known = [here, away].map(|id| json!({"type": "public-key", "id": text(&id)}));
    let asked = making(&change(wish(), "/excludeCredentials", json!(known)));
    let asked = asked.ok().unwrap();
    let exists = |have: &[(&str, &[u8])]| made(&asked, have, CHECKED).err();
    // One on another device is no reason against one here.
    assert_eq!(exists(&[]), None);
    assert_eq!(exists(&[("example.org", &[3; 32])]), None);
    assert_eq!(exists(&[("other.example", &here)]), None);
    assert_eq!(exists(&[("example.org", &here)]), Some(Refusal::Exists));

    let asked = change(
        wish(),
        "/authenticatorSelection",
        json!({"userVerification": "required"}),
    );
    let asked = making(&asked).ok().unwrap();
    assert_eq!(
        made(&asked, &[], unchecked).err(),
        Some(Refusal::NotChecked)
    );
    let (passkey, _) = made(&asked, &[], CHECKED).ok().unwrap();
    let signed = |asked: &Value, truth| {
        let asked = signing(asked).ok().unwrap();
        sign_on_device(&asked, &passkey, truth, PAGE, &chip).err()
    };
    let strict = change(entry(), "/userVerification", "required".into());
    assert_eq!(signed(&strict, unchecked), Some(Refusal::NotChecked));
    assert_eq!(signed(&strict, CHECKED), None);
    let other = json!([{"type": "public-key", "id": text(&away)}]);
    let other = change(entry(), "/allowCredentials", other);
    assert_eq!(signed(&other, CHECKED), Some(Refusal::NotAsked));
    let site = change(entry(), "/rpId", "www.example.org".into());
    assert_eq!(signed(&site, CHECKED), Some(Refusal::OtherWebsite));
    assert_eq!(signing(&other).ok().unwrap().wanted(), [away.to_vec()]);
}

#[test]
fn the_address_of_a_page() {
    for (origin, address) in [
        ("https://example.org", "example.org"),
        ("https://login.example.org:8443", "login.example.org"),
        ("https://xn--bcher-kva.example", "xn--bcher-kva.example"),
        ("https://localhost:3000", "localhost"),
    ] {
        assert_eq!(address_of(origin), Some(address));
    }
    for origin in [
        "",
        "null",
        "example.org",
        "https://",
        "http://example.org",
        "http://localhost",
        "HTTPS://example.org",
        "https://example.org/",
        "https://example.org/page",
        "https://example.org:",
        "https://example.org:443443",
        "https://example.org:44a",
        "https://example.org:8443:8443",
        "https://ada@example.org",
        "https://ada:b@example.org",
        "https://Example.org",
        "https://example.org.",
        "https://b\u{fc}cher.example",
        "https://192.0.2.1",
        "https://[2001:db8::1]",
        " https://example.org",
        "android:apk-key-hash:AAAA",
    ] {
        assert_eq!(address_of(origin), None, "{origin:?}");
    }
}
