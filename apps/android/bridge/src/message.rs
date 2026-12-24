// SPDX-License-Identifier: GPL-3.0-only
//! The messages, and the answer to each of them.

use goreecloud_vault_app::vault::{
    Ask, Capture, Effect, Finger, Line, Page, Place, Secret, Setting, Tone, Vault, View,
};
use goreecloud_vault_passwords::Kinds;
use serde::{Deserialize, Serialize};
use std::io::{self, Write};
use std::path::PathBuf;
use zeroize::Zeroizing;

#[derive(Deserialize)]
#[serde(tag = "ask", rename_all = "kebab-case", deny_unknown_fields)]
enum Message {
    Unlock {
        secret: Secret,
        recovery: bool,
    },
    Lock {},
    Choose {
        secret: Secret,
    },
    Typed {
        secret: Secret,
    },
    WroteItDown {},
    Bring {
        path: PathBuf,
    },
    Confirm {
        secret: Secret,
    },
    BackAStep {},
    NewPassphrase {},
    Go {
        page: Tab,
    },
    Search {
        text: String,
    },
    Pick {
        id: u32,
    },
    Show {
        on: bool,
    },
    CopyPassword {},
    CopyUser {},
    CopyFrom {
        id: u32,
    },
    Edit {
        existing: bool,
    },
    Make {
        length: usize,
        letters: bool,
        digits: bool,
        symbols: bool,
    },
    Save {
        name: String,
        user: String,
        site: String,
        note: String,
    },
    Remove {},
    BackUp {},
    PickCopy {
        index: usize,
    },
    Restore {},
    LeaveClosed {},
    LockAfter {},
    ClearAfter {},
    Appearance {},
    Screenshots {
        choice: Choice,
    },
    SecretScreenshots {
        choice: Choice,
    },
    Recents {},
    FingerOn {
        secret: Secret,
    },
    FingerSealed {
        sealed: Vec<u8>,
    },
    FingerOff {
        changed: bool,
    },
    FingerOpen {
        secret: Zeroizing<Vec<u8>>,
    },
    Touch {},
    Tick {},
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Tab {
    Passwords,
    Backups,
    Settings,
    Screenshots,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Choice {
    Block,
    UntilLocked,
    Always,
}

impl From<Choice> for Capture {
    fn from(choice: Choice) -> Self {
        match choice {
            Choice::Block => Self::Block,
            Choice::UntilLocked => Self::UntilLocked,
            Choice::Always => Self::Always,
        }
    }
}

impl From<Capture> for Choice {
    fn from(capture: Capture) -> Self {
        match capture {
            Capture::Block => Self::Block,
            Capture::UntilLocked => Self::UntilLocked,
            Capture::Always => Self::Always,
        }
    }
}

impl From<Message> for Ask {
    fn from(message: Message) -> Self {
        match message {
            Message::Unlock { secret, recovery } => Self::Unlock(secret, recovery),
            Message::Lock {} => Self::Lock,
            Message::Choose { secret } => Self::Choose(secret),
            Message::Typed { secret } => Self::Typed(secret),
            Message::WroteItDown {} => Self::WroteItDown,
            Message::Bring { path } => Self::Bring(path),
            Message::Confirm { secret } => Self::Confirm(secret),
            Message::BackAStep {} => Self::BackAStep,
            Message::NewPassphrase {} => Self::NewPassphrase,
            Message::Go { page } => Self::Go(match page {
                Tab::Passwords => Page::Passwords,
                Tab::Backups => Page::Backups,
                Tab::Settings => Page::Settings,
                Tab::Screenshots => Page::Screenshots,
            }),
            Message::Search { text } => Self::Search(text),
            Message::Pick { id } => Self::Pick(id),
            Message::Show { on } => Self::ShowPassword(on),
            Message::CopyPassword {} => Self::CopyPassword,
            Message::CopyUser {} => Self::CopyUser,
            Message::CopyFrom { id } => Self::CopyFrom(id),
            Message::Edit { existing } => Self::Edit(existing),
            Message::Make {
                length,
                letters,
                digits,
                symbols,
            } => Self::MakeAnother(
                length,
                Kinds {
                    letters,
                    digits,
                    symbols,
                },
            ),
            Message::Save {
                name,
                user,
                site,
                note,
            } => Self::Save([name, user, site, note]),
            Message::Remove {} => Self::Remove,
            Message::BackUp {} => Self::BackUp,
            Message::PickCopy { index } => Self::PickCopy(index),
            Message::Restore {} => Self::Restore,
            Message::LeaveClosed {} => Self::LeaveClosed,
            Message::LockAfter {} => Self::Setting(Setting::LockAfter),
            Message::ClearAfter {} => Self::Setting(Setting::ClearAfter),
            Message::Appearance {} => Self::Setting(Setting::Appearance),
            Message::Screenshots { choice } => Self::Setting(Setting::Screenshots(choice.into())),
            Message::SecretScreenshots { choice } => {
                Self::Setting(Setting::SecretScreenshots(choice.into()))
            }
            Message::Recents {} => Self::Setting(Setting::Recents),
            Message::FingerOn { secret } => Self::FingerOn(secret),
            Message::FingerSealed { sealed } => Self::FingerSealed(sealed),
            Message::FingerOff { changed } => Self::FingerOff(changed),
            Message::FingerOpen { secret } => Self::FingerOpen(secret),
            Message::Touch {} => Self::Touch,
            Message::Tick {} => Self::Tick,
        }
    }
}

#[derive(Serialize)]
struct Words<'a> {
    title: &'a str,
    text: &'a str,
}

#[derive(Serialize)]
struct Entry<'a> {
    id: u32,
    name: &'a str,
    user: &'a str,
    changed: &'a str,
}

#[derive(Serialize)]
struct Whole<'a> {
    id: u32,
    name: &'a str,
    user: &'a str,
    site: &'a str,
    note: &'a str,
    changed: &'a str,
    readable: bool,
}

#[derive(Serialize)]
struct Copied<'a> {
    text: &'a str,
    seconds: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Answer<'a> {
    place: &'a str,
    page: &'a str,
    tone: &'a str,
    note: &'a str,
    step: u8,
    replacing: bool,
    brought: bool,
    groups: Vec<&'a str>,
    rows: Vec<Entry<'a>>,
    total: usize,
    picked: Option<Whole<'a>>,
    password: Option<&'a str>,
    fresh: Option<&'a str>,
    form: u32,
    editing: bool,
    backups: Vec<Words<'a>>,
    copies: Vec<Words<'a>>,
    picked_copy: usize,
    lock_after: u64,
    clear_after: u64,
    dark: bool,
    screenshots: Choice,
    secret_screenshots: Choice,
    hidden_in_recents: bool,
    /// Android must not let anything take a picture of what is shown.
    private: bool,
    /// Put this on the clipboard, and take it away again.
    copy: Option<Copied<'a>>,
    finger: &'a str,
    /// What Android sealed. It is told only while a fingerprint may open the vault.
    sealed: Option<&'a [u8]>,
    /// Seal this so that only a finger gets it back.
    seal: Option<&'a [u8]>,
}

impl<'a> Answer<'a> {
    fn new(view: &'a View, effect: &'a Effect) -> Self {
        let words = |lines: &'a [Line]| {
            let words = lines.iter().map(|line| Words {
                title: &line.title,
                text: &line.text,
            });
            words.collect()
        };
        let rows = view.rows.iter().map(|row| Entry {
            id: row.id,
            name: &row.name,
            user: &row.user,
            changed: &row.changed,
        });
        let picked = view.picked.as_ref().map(|(id, picked)| Whole {
            id: *id,
            name: &picked.name,
            user: &picked.user,
            site: &picked.site,
            note: &picked.note,
            changed: &picked.changed,
            readable: picked.readable,
        });
        Self {
            place: match view.place {
                Place::SettingUp => "setting-up",
                Place::Locked => "locked",
                Place::Open => "open",
                Place::OldFile => "old-file",
            },
            page: match view.page {
                Page::Passwords => "passwords",
                Page::Edit => "edit",
                Page::Backups => "backups",
                Page::Settings => "settings",
                Page::Screenshots => "screenshots",
            },
            tone: match view.note.tone {
                Tone::Plain => "plain",
                Tone::Good => "good",
                Tone::Bad => "bad",
            },
            note: &view.note.text,
            step: view.step,
            replacing: view.replacing,
            brought: view.brought,
            groups: view.groups.iter().map(|group| group.as_str()).collect(),
            rows: rows.collect(),
            total: view.total,
            picked,
            password: view.password.as_ref().map(|text| text.as_str()),
            fresh: view.fresh.as_ref().map(|text| text.as_str()),
            form: view.form,
            editing: view.editing,
            backups: words(&view.backups),
            copies: words(&view.copies),
            picked_copy: view.picked_copy,
            lock_after: view.lock_after,
            clear_after: view.clear_after,
            dark: view.dark,
            screenshots: view.screenshots.into(),
            secret_screenshots: view.secret_screenshots.into(),
            hidden_in_recents: view.hidden_in_recents,
            private: view.covered_when_left(),
            copy: match effect {
                Effect::Copy(text, seconds) => Some(Copied {
                    text,
                    seconds: *seconds,
                }),
                Effect::None | Effect::Seal(_) => None,
            },
            finger: match view.finger {
                Finger::Off => "off",
                Finger::PassphraseFirst => "passphrase-first",
                Finger::Ready(_) => "ready",
            },
            sealed: match &view.finger {
                Finger::Ready(sealed) => Some(sealed),
                Finger::Off | Finger::PassphraseFirst => None,
            },
            seal: match effect {
                Effect::Seal(secret) => Some(secret.as_bytes()),
                Effect::None | Effect::Copy(..) => None,
            },
        }
    }
}

struct Length(usize);

impl Write for Length {
    fn write(&mut self, part: &[u8]) -> io::Result<usize> {
        self.0 += part.len();
        Ok(part.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Memory of the right size at once: a buffer that grows leaves copies behind,
/// and this one can hold a password.
fn written(answer: &Answer) -> serde_json::Result<Zeroizing<Vec<u8>>> {
    let mut length = Length(0);
    serde_json::to_writer(&mut length, answer)?;
    let mut out = Zeroizing::new(Vec::with_capacity(length.0));
    serde_json::to_writer(&mut *out, answer)?;
    Ok(out)
}

/// Do what a message says. One that nobody understands changes nothing, and its
/// text is not repeated: it could hold a secret.
pub fn answer(vault: &mut Vault, message: &[u8]) -> Result<Zeroizing<Vec<u8>>, &'static str> {
    let message: Message =
        serde_json::from_slice(message).map_err(|_| "Vault did not understand its own app.")?;
    let effect = vault.handle(message.into());
    let answer = Answer::new(vault.view(), &effect);
    written(&answer).map_err(|_| "Vault could not answer its own app.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_written_without_a_second_copy() {
        let view = View {
            password: Some(String::from("made-up").into()),
            ..View::default()
        };
        let effect = Effect::None;
        let out = written(&Answer::new(&view, &effect)).unwrap();
        assert_eq!(out.len(), out.capacity());
    }
}
