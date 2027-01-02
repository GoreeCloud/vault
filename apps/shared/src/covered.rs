// SPDX-License-Identifier: GPL-3.0-only
//! One-time codes that came from another password manager and lie covered in a
//! record beside their login. `docs/MOVING-IN.md` says how they got there.

use goreecloud_vault_catalog::RecordKind;
use goreecloud_vault_chamber::anchor::Anchor;
use goreecloud_vault_chamber::contents::{Contents, EditError, ItemId};
use goreecloud_vault_chamber::live::{LiveChamber, LiveError};
use goreecloud_vault_codes::{Code, Problem, Typed, read, typed};
use goreecloud_vault_records::kinds::KIND;
use goreecloud_vault_records::{Field, Record};
use zeroize::Zeroizing;

/// How the record beside a login is called: its name, and this.
const BESIDE: &str = ", more";

/// The name of the login that this record lies beside.
pub(crate) fn beside(record: &str) -> Option<&str> {
    record.strip_suffix(BESIDE)
}

fn is_link(text: &str) -> bool {
    let start = text.trim_start().get(..10);
    start.is_some_and(|start| start.eq_ignore_ascii_case("otpauth://"))
}

/// `totp`, `totp-2` and so on, or a link that says by itself what it is.
fn is_code(field: &Field) -> bool {
    let number = field.label.strip_prefix("totp");
    let number = number.map(|rest| rest.strip_prefix('-').unwrap_or(rest));
    let named = number.is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()));
    field.secret && !field.text.trim().is_empty() && (named || is_link(&field.text))
}

/// A link without a name makes the same codes. It gets the name of its login.
fn named(link: &str, name: &str) -> Option<Zeroizing<String>> {
    let (_, settings) = link.split_once('?')?;
    let mut text = Zeroizing::new(String::with_capacity(20 + name.len() * 3 + settings.len()));
    text.push_str("otpauth://totp/");
    for byte in name.bytes() {
        let digit = |n: u8| char::from(b"0123456789ABCDEF"[usize::from(n)]);
        text.extend(['%', digit(byte >> 4), digit(byte & 15)]);
    }
    text.push('?');
    text.push_str(settings);
    Some(text)
}

fn code(text: &str, name: &str, user: &str) -> Result<Code, Problem> {
    let text = text.trim();
    if !is_link(text) {
        if text.contains("://") {
            return Err(Problem::Function); // another company's own kind
        }
        return typed(&Typed {
            service: name.into(),
            account: user.into(),
            key: Zeroizing::new(text.to_owned()),
            ..Typed::default()
        });
    }
    let mut code = match read(text) {
        Err(Problem::NoName) => read(&named(text, name).ok_or(Problem::NoName)?)?,
        read => read?,
    };
    // With one name only, nobody knows which of the two it is. The login does.
    if code.account().is_empty() && !code.service().eq_ignore_ascii_case(name) {
        let only = code.service().to_owned();
        code.rename(name, &only)?;
    }
    Ok(code)
}

/// A user name that stands in a record which is no login.
pub(crate) fn user(record: &Record) -> &str {
    let mut fields = record.fields().iter();
    let user = fields.find(|field| field.label == "login");
    user.map_or("", |field| &field.text)
}

/// Whether Vault cannot make such a code at all. Otherwise something is wrong in
/// it.
pub(crate) fn is_a_kind(why: &Problem) -> bool {
    matches!(
        why,
        Problem::Counts | Problem::Function | Problem::Other(_) | Problem::Setting
    )
}

/// What a record holds once its codes are taken out.
pub(crate) struct Taken {
    pub codes: Vec<Code>,
    /// Why Vault cannot make others. They stay where they are.
    pub odd: Vec<Problem>,
    /// What stays. `None` if nothing does, so that the record can go.
    pub rest: Option<Record>,
}

/// `None` if there is no one-time code in it. `name` and `user` are those of its
/// login, or of the record itself.
pub(crate) fn take(record: &Record, name: &str, user: &str) -> Option<Taken> {
    let (mut codes, mut odd) = (Vec::new(), Vec::new());
    let mut stay = Vec::new();
    for field in record.fields() {
        if is_code(field) {
            match code(&field.text, name, user) {
                Ok(code) => {
                    codes.push(code);
                    continue;
                }
                Err(why) => odd.push(why),
            }
        }
        stay.push(field.clone());
    }
    if codes.is_empty() && odd.is_empty() {
        return None;
    }
    let empty = stay.iter().all(|field| field.label == KIND);
    if empty && beside(record.name()).is_none() {
        // The name of the record is gone with it, so its codes have to carry it.
        for code in &mut codes {
            let account = code.account().to_owned();
            if code.rename(name, &account).is_err() {
                return None;
            }
        }
    }
    let rest = match empty {
        true => None,
        // It was a record before, and has less in it now.
        false => Some(Record::new(record.name(), stay, record.changed).ok()?),
    };
    Some(Taken { codes, odd, rest })
}

/// All versions of a code, in an order that is the same on every device. `None`
/// if this version of Vault cannot read one of them.
pub(crate) fn versions(contents: &Contents, item: ItemId) -> Option<Vec<Code>> {
    let mut values: Vec<_> = contents.values(item).collect();
    values.sort_by(|a, b| a.payload.cmp(&b.payload));
    let read = values.into_iter().map(|value| {
        Code::from_bytes(&value.payload)
            .ok()
            .filter(|_| value.kind == RecordKind::Totp)
    });
    read.collect()
}

/// What can be shown and copied. Two devices can have given it other names or
/// another login. It still makes the same codes, and nobody may be kept out of a
/// website because of a name.
pub(crate) fn read_code(contents: &Contents, item: ItemId) -> Option<Code> {
    let mut all = versions(contents, item)?.into_iter();
    let first = all.next()?;
    all.all(|other| other.same_as(&first)).then_some(first)
}

/// What can be changed or removed: only what nobody has to choose about first.
pub(crate) fn settled_code(contents: &Contents, item: ItemId) -> Option<Code> {
    let mut all = versions(contents, item)?;
    let only = all.pop()?;
    all.is_empty().then_some(only)
}

/// Every code that can be shown.
pub(crate) fn known(contents: &Contents) -> Vec<Code> {
    let items = contents.items();
    items.filter_map(|item| read_code(contents, item)).collect()
}

/// Do not let moving-in create a second record from an unresolved version.
pub(crate) const UNRESOLVED_IMPORT: &str =
    "A one-time code has versions that need a decision. Nothing was changed.";

pub(crate) fn unresolved_match<'a>(
    contents: &Contents,
    incoming: impl IntoIterator<Item = &'a Code>,
) -> bool {
    let incoming: Vec<_> = incoming.into_iter().collect();
    if incoming.is_empty() {
        return false;
    }
    contents
        .items()
        .filter(|&item| read_code(contents, item).is_none())
        .flat_map(|item| contents.values(item))
        .filter(|value| value.kind == RecordKind::Totp)
        .filter_map(|value| Code::from_bytes(&value.payload).ok())
        .any(|version| incoming.iter().any(|code| version.same_as(code)))
}

/// Store these, unless they are there, and say which ones are new. One that is
/// there without a login gets the one that it belongs to. `is_login` says whether
/// a login is still there.
pub(crate) fn store<A: Anchor>(
    live: &mut LiveChamber<A>,
    codes: Vec<(Code, Option<ItemId>)>,
    is_login: impl Fn(ItemId) -> bool,
    now: u64,
) -> Result<Vec<ItemId>, LiveError> {
    let contents = live.contents();
    // The public moving-in flows explain this refusal before anything is written.
    // Keep the same guard here, in case a future caller forgets the check.
    if unresolved_match(contents, codes.iter().map(|(code, _)| code)) {
        return Err(EditError::UnknownItem.into());
    }
    let mut known: Vec<_> = contents
        .items()
        .filter_map(|item| Some((item, read_code(contents, item)?)))
        .collect();
    let (mut new, mut changed) = (Vec::<Code>::new(), Vec::new());
    for (mut code, login) in codes {
        code.login = login.map(ItemId::to_bytes);
        if let Some((item, there)) = known.iter_mut().find(|(_, there)| there.same_as(&code)) {
            let linked = there.login.as_ref().and_then(|id| ItemId::from_bytes(id));
            if code.login.is_some()
                && !linked.is_some_and(&is_login)
                && settled_code(contents, *item).is_some()
            {
                (there.login, there.changed) = (code.login, now);
                changed.push((*item, there.to_bytes()));
            }
        } else if !new.iter().any(|there| there.same_as(&code)) {
            code.changed = now;
            new.push(code);
        }
    }
    if new.is_empty() && changed.is_empty() {
        return Ok(Vec::new());
    }
    live.change(|draft| {
        for (item, bytes) in changed {
            draft.replace_payload(item, bytes)?;
        }
        let new = new
            .iter()
            .map(|code| draft.add_record(RecordKind::Totp, code.to_bytes()));
        new.collect::<Result<_, EditError>>()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "JBSWY3DPEHPK3PXPJBSWY3DP";

    fn record(name: &str, fields: &[(&str, &str, bool)]) -> Record {
        let fields = fields.iter().map(|(label, text, secret)| Field {
            label: (*label).into(),
            text: String::from(*text).into(),
            secret: *secret,
        });
        Record::new(name, fields.collect(), 7).ok().unwrap()
    }

    fn names(taken: &Taken) -> Vec<(&str, &str)> {
        let codes = taken.codes.iter();
        codes.map(|code| (code.service(), code.account())).collect()
    }

    #[test]
    fn takes_a_key_and_a_link_and_leaves_the_rest() {
        let link = format!("otpauth://totp/Mail:ada?secret={KEY}&digits=8");
        let more = record(
            "Post, more",
            &[
                ("vault-kind", "other", false),
                ("totp", "jbsw y3dp ehpk 3pxp jbsw y3dp", true),
                ("second-code", &link, true),
                ("site-2", "https://other.example", false),
            ],
        );
        let taken = take(&more, "Post", "me").unwrap();
        assert_eq!(names(&taken), [("Post", "me"), ("Mail", "ada")]);
        assert_eq!((taken.codes[0].digits(), taken.codes[1].digits()), (6, 8));
        assert!(taken.odd.is_empty());
        let rest = taken.rest.unwrap();
        let labels: Vec<_> = rest.fields().iter().map(|f| &*f.label).collect();
        assert_eq!(labels, ["vault-kind", "site-2"]);
        assert_eq!((rest.name(), rest.changed), ("Post, more", 7));
    }

    #[test]
    fn a_record_that_holds_nothing_else_can_go() {
        let only = [("vault-kind", "other", false), ("totp", KEY, true)];
        let taken = take(&record("Post, more", &only), "Post", "me").unwrap();
        assert!(taken.rest.is_none() && taken.codes.len() == 1);
        // Its name is kept in the code.
        let link = format!("otpauth://totp/Mail:ada?secret={KEY}");
        let only = [("totp", &*link, true)];
        let taken = take(&record("My post", &only), "My post", "").unwrap();
        assert!(taken.rest.is_none());
        assert_eq!(names(&taken), [("My post", "ada")]);
    }

    #[test]
    fn a_name_that_is_missing_comes_from_the_login() {
        let all = [
            (format!("otpauth://totp/?secret={KEY}"), ("Größe 1", "")),
            (format!("OTPAUTH://totp/?secret={KEY}"), ("Größe 1", "")),
            (
                format!("otpauth://totp/ada?secret={KEY}"),
                ("Größe 1", "ada"),
            ),
            (
                format!("otpauth://totp/gr%C3%B6%C3%9Fe%201?secret={KEY}"),
                ("größe 1", ""),
            ),
            (format!("otpauth://totp/A:b?secret={KEY}"), ("A", "b")),
        ];
        for (link, wanted) in &all {
            let more = record("Größe 1, more", &[("totp", link, true)]);
            let taken = take(&more, "Größe 1", "").unwrap();
            assert_eq!(names(&taken), [*wanted], "{link}");
        }
    }

    #[test]
    fn what_vault_cannot_make_stays_where_it_is() {
        for (text, why) in [
            (format!("steam://{KEY}"), Problem::Function),
            (
                format!("otpauth://hotp/A:b?secret={KEY}&counter=1"),
                Problem::Counts,
            ),
            (
                format!("otpauth://totp/A:b?secret={KEY}&algorithm=MD5"),
                Problem::Function,
            ),
            ("not a key at all".into(), Problem::Key),
        ] {
            let more = record("Game, more", &[("totp", &text, true)]);
            let taken = take(&more, "Game", "").unwrap();
            assert_eq!(
                (taken.codes.len(), &taken.odd[..]),
                (0, &[why][..]),
                "{text}"
            );
            assert!(taken.rest.unwrap() == more, "nothing is lost");
        }
    }

    #[test]
    fn unresolved_readable_versions_block_moving_in_without_guessing() {
        let code = read(&format!("otpauth://totp/Example?secret={KEY}")).unwrap();
        let other = read("otpauth://totp/Other?secret=KRSXG5CTMVRXEZLUKRSXG5CT").unwrap();
        let unrelated = read("otpauth://totp/Third?secret=GEZDGNBVGY3TQOJQ").unwrap();
        let (old, item) = Contents::default()
            .edit(|draft| draft.add_record(RecordKind::Totp, code.to_bytes()))
            .unwrap();
        let mut first_name = code.clone();
        first_name.rename("First name", "").unwrap();
        let first = old
            .edit(|draft| draft.replace_payload(item, first_name.to_bytes()))
            .unwrap()
            .0;
        for second in [other.to_bytes(), Zeroizing::new(vec![0])] {
            let second = old
                .edit(|draft| draft.replace_payload(item, second))
                .unwrap()
                .0;
            let both = first.combine(&second).unwrap();
            assert!(read_code(&both, item).is_none());
            assert!(unresolved_match(&both, [&code]));
            assert!(!unresolved_match(&both, [&unrelated]));
        }
        let mut renamed = code.clone();
        renamed.rename("New name", "").unwrap();
        let second = old
            .edit(|draft| draft.replace_payload(item, renamed.to_bytes()))
            .unwrap()
            .0;
        let both = first.combine(&second).unwrap();
        assert!(read_code(&both, item).is_some());
        assert!(!unresolved_match(&both, [&code]));
    }

    #[test]
    fn other_fields_are_no_codes() {
        for field in [
            ("totp", KEY, false),
            ("totp", "  ", true),
            ("totp-extra", KEY, true),
            ("pin", "123456", true),
            ("site", "otpauth://totp/A?secret=x", false),
        ] {
            assert!(take(&record("A, more", &[field]), "A", "").is_none());
        }
        let many = record("A, more", &[("totp", KEY, true), ("totp-2", KEY, true)]);
        assert_eq!(take(&many, "A", "").unwrap().codes.len(), 2);
    }
}
