// SPDX-License-Identifier: GPL-3.0-only
//! What a project says about the secrets that its programs need.
//!
//! The file `vault.env` names them and holds none, so it can be shared:
//!
//! ```text
//! DB_USER     = shop-database.login
//! DB_PASSWORD = shop-database
//! TLS_KEY     = @shop-certificate.private
//! PORT        = "8080"
//! ```
//!
//! Other files, such as `compose.yaml`, name secrets as `vault://me/shop-database`.

use crate::Done;
use goreecloud_vault_app::vault::Secret;
use goreecloud_vault_records::is_label;
use serde::{Deserialize, Serialize};
use std::fmt;

/// A field of an item, by name.
#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct Wanted {
    pub user: Option<String>,
    pub item: String,
    pub field: Option<String>,
}

impl Wanted {
    /// `item`, `item.field`, or either after `vault://user/`.
    pub fn parse(text: &str) -> Option<Self> {
        let (user, rest) = match text.strip_prefix("vault://") {
            Some(rest) => rest
                .split_once('/')
                .map(|(user, rest)| (Some(user), rest))?,
            None => (None, text),
        };
        let (item, field) = match rest.split_once('.') {
            Some((item, field)) => (item, Some(field)),
            None => (rest, None),
        };
        let fine = is_label(item) && user.is_none_or(is_label) && field.is_none_or(is_label);
        fine.then(|| Self {
            user: user.map(str::to_owned),
            item: item.into(),
            field: field.map(str::to_owned),
        })
    }
}

impl fmt::Display for Wanted {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if let Some(user) = &self.user {
            write!(f, "vault://{user}/")?;
        }
        f.write_str(&self.item)?;
        match &self.field {
            Some(field) => write!(f, ".{field}"),
            None => Ok(()),
        }
    }
}

/// Where the value of a variable comes from.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    Plain(String),
    Secret(Wanted),
    /// The path of a file that holds the secret, for programs that want one.
    File(Wanted),
}

impl Source {
    pub fn parse(text: &str) -> Option<Self> {
        if let Some(plain) = text.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
            return (!plain.contains(['"', '\\'])).then(|| Self::Plain(plain.into()));
        }
        match text.strip_prefix('@') {
            Some(name) => Wanted::parse(name).map(Self::File),
            None => Wanted::parse(text).map(Self::Secret),
        }
    }
}

/// A project may come from anybody. These decide which programs run and what
/// they load, and no program needs a secret in one of them.
fn dangerous(name: &str) -> bool {
    const NEVER: [&str; 17] = [
        "BASH_ENV",
        "ENV",
        "GCONV_PATH",
        "GIT_EXEC_PATH",
        "GIT_SSH",
        "GIT_SSH_COMMAND",
        "HOME",
        "IFS",
        "JAVA_TOOL_OPTIONS",
        "NODE_OPTIONS",
        "PATH",
        "PERL5LIB",
        "PERL5OPT",
        "PYTHONPATH",
        "PYTHONSTARTUP",
        "RUBYOPT",
        "SHELLOPTS",
    ];
    NEVER.contains(&name) || name.starts_with("LD_") || name.starts_with("BASH_FUNC_")
}

pub fn variable(name: &str) -> Done<()> {
    let mut bytes = name.bytes();
    let first = bytes
        .next()
        .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_');
    if !first || !bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return Err(
            "The name of a variable has letters, digits and _, such as DB_PASSWORD.".into(),
        );
    }
    match dangerous(name) {
        true => Err(format!(
            "Vault does not set {name}: it decides which programs run."
        )),
        false => Ok(()),
    }
}

/// Read a `vault.env`. A mistake names the line, but never its text: somebody
/// could have written a secret there.
pub fn read(text: &str) -> Done<Vec<(String, Source)>> {
    let mut found: Vec<(String, Source)> = Vec::new();
    for (at, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let wrong = |why: &str| format!("Line {}: {why}", at + 1);
        let (name, value) = line
            .split_once('=')
            .ok_or_else(|| wrong("This is not NAME = secret."))?;
        let (name, value) = (name.trim(), value.trim());
        variable(name).map_err(|why| wrong(&why))?;
        if found.iter().any(|(other, _)| other == name) {
            return Err(wrong(&format!("{name} is set twice.")));
        }
        // A comment may follow anything that is not in quotes.
        let value = match value.starts_with('"') {
            true => value,
            false => value
                .split_once(" #")
                .map_or(value, |(value, _)| value.trim()),
        };
        let source = Source::parse(value).ok_or_else(|| {
            wrong("After = comes the name of a secret, such as shop-database.login. Text that is not secret stands in \"quotes\". Never write a secret here.")
        })?;
        found.push((name.into(), source));
    }
    Ok(found)
}

/// How a secret has to be written into a file of some kind.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Form {
    /// YAML, JSON and TOML all read a JSON string.
    Quoted,
    Raw,
}

fn form(name: &str) -> Form {
    let end = name.rsplit_once('.').map(|(_, end)| end.to_lowercase());
    match end.as_deref() {
        Some("yaml" | "yml" | "json" | "toml") => Form::Quoted,
        _ => Form::Raw,
    }
}

/// Put the secrets where a text names them as `vault://user/item.field`. The
/// name of the file decides how, so that a secret with odd characters cannot
/// change what the file means.
pub fn fill(
    name: &str,
    text: &str,
    mut get: impl FnMut(&Wanted) -> Done<Secret>,
) -> Done<(Secret, usize)> {
    const START: &str = "vault://";
    let form = form(name);
    let mut out = Secret::new(String::with_capacity(text.len() * 2 + 4096));
    let (mut rest, mut count) = (text, 0);
    while let Some(at) = rest.find(START) {
        let line = text[..text.len() - rest.len() + at].matches('\n').count() + 1;
        let wrong = |why: &str| format!("{name}, line {line}: {why}");
        let (before, from) = rest.split_at(at);
        let part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '-' | '_');
        let end = from[START.len()..]
            .find(|c| !part(c))
            .map_or(from.len(), |end| end + START.len());
        let (word, after) = from.split_at(end);
        let wanted = Wanted::parse(word)
            .ok_or_else(|| wrong("This is not the name of a secret, such as vault://me/shop."))?;
        let secret = get(&wanted).map_err(|why| wrong(&why))?;
        match form {
            Form::Raw => {
                let odd = |c: char| c.is_whitespace() || c.is_control() || "\"'\\$`#;".contains(c);
                if secret.contains(odd) {
                    return Err(wrong(&format!(
                        "{wanted} has characters that this file could misread. Use a variable for it."
                    )));
                }
                out.push_str(before);
                out.push_str(&secret);
                rest = after;
            }
            Form::Quoted => {
                let quote = before.chars().last().filter(|c| matches!(c, '"' | '\''));
                let (before, after) = match quote {
                    Some(quote) => (
                        &before[..before.len() - 1],
                        after.strip_prefix(quote).ok_or_else(|| {
                            wrong("The name of a secret has to stand alone between the quotes.")
                        })?,
                    ),
                    None => (before, after),
                };
                let alone = before.is_empty() || before.ends_with([' ', '\t', '\n', '[', '=', ':']);
                let ends = after.is_empty() || after.starts_with([' ', '\r', '\n', ',', ']', '}']);
                if !alone || !ends {
                    return Err(wrong("The name of a secret has to stand alone as a value."));
                }
                out.push_str(before);
                let quoted = serde_json::to_string(&**secret).map_err(|e| e.to_string())?;
                out.push_str(&Secret::new(quoted));
                rest = after;
            }
        }
        count += 1;
    }
    out.push_str(rest);
    Ok((out, count))
}

/// What one program gets.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct Plan {
    pub env: Vec<(String, Source)>,
    /// Name and text of files in which the secrets are still only named.
    pub files: Vec<(String, String)>,
    /// SSH keys that it may sign with, without getting them.
    pub ssh: Vec<Wanted>,
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self.env.is_empty() && self.files.is_empty() && self.ssh.is_empty()
    }

    /// Every secret by name, for a person to agree to.
    pub fn wants(&self) -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        for (name, source) in &self.env {
            match source {
                Source::Plain(_) => {}
                Source::Secret(wanted) => found.push(format!("{wanted} as {name}")),
                Source::File(wanted) => found.push(format!("{wanted} as a file, in {name}")),
            }
        }
        for (name, text) in &self.files {
            // Whatever is wrong is said when it is filled.
            let _ = fill(name, text, |wanted| {
                found.push(format!("{wanted} in {name}"));
                Ok(Secret::new("x".into()))
            });
        }
        for wanted in &self.ssh {
            found.push(format!("{wanted} to sign with"));
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wanted(text: &str) -> Wanted {
        Wanted::parse(text).unwrap()
    }

    #[test]
    fn names_of_secrets() {
        for text in [
            "shop",
            "shop.login",
            "vault://anna/shop",
            "vault://me/a-b.c-d",
        ] {
            assert_eq!(wanted(text).to_string(), text);
        }
        for text in [
            "",
            ".",
            "shop.",
            ".login",
            "Shop",
            "shop login",
            "shop.a.b",
            "vault://shop",
            "vault://me/",
            "vault:///shop",
            "vault://me/a/b",
            "https://me/shop",
            "8080",
            "a_b",
        ] {
            assert_eq!(Wanted::parse(text), None, "{text}");
        }
    }

    #[test]
    fn a_project_file() {
        let text = "# shop\n\n A = shop\nB=shop.login # who\n C = @cert.private\nD = \"8080 # x\"\nE = \"\"\n";
        let plain = |text: &str| Source::Plain(text.into());
        assert_eq!(
            read(text).unwrap(),
            [
                ("A".into(), Source::Secret(wanted("shop"))),
                ("B".into(), Source::Secret(wanted("shop.login"))),
                ("C".into(), Source::File(wanted("cert.private"))),
                ("D".into(), plain("8080 # x")),
                ("E".into(), plain("")),
            ]
        );
    }

    #[test]
    fn a_mistake_is_found_and_never_repeated() {
        for text in [
            "A",
            "A = hunter2-Secret!",
            "A = \"a\"b\"",
            "A = ",
            "A = \"hunter2-Secret",
            "1A = shop",
        ] {
            let why = read(&format!("\n{text}\n")).unwrap_err();
            assert!(why.starts_with("Line 2: "), "{why}");
            assert!(!why.contains("hunter2"), "{why}");
        }
        assert!(read("A = shop\nA = shop").unwrap_err().contains("twice"));
        for name in [
            "PATH",
            "LD_PRELOAD",
            "BASH_ENV",
            "NODE_OPTIONS",
            "GIT_SSH_COMMAND",
        ] {
            let why = read(&format!("{name} = \"x\"")).unwrap_err();
            assert!(why.contains("which programs run"), "{why}");
        }
    }

    #[test]
    fn a_secret_cannot_change_what_a_file_means() {
        let odd = "a\"b\\c\nd: '#";
        let get = |_: &Wanted| Ok(Secret::new(odd.into()));
        let quoted = serde_json::to_string(odd).unwrap();
        for (before, after) in [
            ("a: vault://me/x\nb: 1", format!("a: {quoted}\nb: 1")),
            ("a: 'vault://me/x.y'\n", format!("a: {quoted}\n")),
            ("- vault://me/x", format!("- {quoted}")),
            ("{\"a\":\"vault://me/x\"}", format!("{{\"a\":{quoted}}}")),
            ("a: [vault://me/x, 2]", format!("a: [{quoted}, 2]")),
            ("nothing", "nothing".into()),
        ] {
            assert_eq!(*fill("c.yaml", before, get).unwrap().0, after);
        }
        for text in [
            "a: http://u:vault://me/x@h",
            "a: \"p vault://me/x\"",
            "a: vault://me/X",
            "a: vault://me/x!",
        ] {
            let why = fill("c.yaml", text, get).unwrap_err();
            assert!(why.starts_with("c.yaml, line 1: "), "{why}");
            assert!(!why.contains(odd));
        }
        assert!(fill("app.conf", "k vault://me/x", get).is_err());
        let calm = |_: &Wanted| Ok(Secret::new("aB3-_.%+=!".into()));
        let (text, count) = fill("app.conf", "\nk=vault://me/x;\nl=vault://me/y", calm).unwrap();
        assert_eq!((&**text, count), ("\nk=aB3-_.%+=!;\nl=aB3-_.%+=!", 2));
    }

    #[test]
    fn a_person_sees_everything_that_is_wanted() {
        let plan = Plan {
            env: read("A = shop\nB = @shop.note\nC = \"x\"").unwrap(),
            files: vec![("c.yaml".into(), "a: vault://me/token".into())],
            ssh: vec![wanted("deploy")],
        };
        let wants = plan.wants().join("|");
        assert_eq!(
            wants,
            "shop as A|shop.note as a file, in B|vault://me/token in c.yaml|deploy to sign with"
        );
    }
}
