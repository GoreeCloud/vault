// SPDX-License-Identifier: GPL-3.0-only
//! What is said over the socket: one question and one answer at a time, each as
//! JSON with its length in front.

use crate::Done;
use crate::action::Action;
use crate::project::Plan;
use crate::store::{Item, Kind};
use goreecloud_vault_app::vault::Secret;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

const MAX_MESSAGE: usize = 8 << 20;

/// A text that somebody has, or one that Vault makes, so that nobody sees it.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Value {
    Given(Secret),
    Password { length: usize, symbols: bool },
    Token,
}

#[derive(Deserialize, Serialize)]
pub struct NewField {
    pub label: String,
    pub value: Value,
    pub secret: bool,
}

/// What an assistant may only do after a person agreed.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Wish {
    See { item: String, field: Option<String> },
    Set { item: String, new: NewField },
    Remove { item: String },
    AddUser { name: String },
    RemoveUser { name: String },
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "do", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Request {
    /// An assistant says so before anything else, and keeps fewer rights.
    Hello {
        assistant: String,
    },
    Status {},
    Unlock {
        user: String,
        phrase: Secret,
        minutes: u64,
    },
    /// All vaults, or that of one user. Everybody may lock.
    Lock {
        user: Option<String>,
    },
    List {
        user: String,
    },
    Look {
        user: String,
        item: String,
    },
    /// Show a secret. A person proves again who they are.
    See {
        user: String,
        item: String,
        field: Option<String>,
        phrase: Secret,
    },
    Add {
        user: String,
        #[serde(with = "crate::store::word")]
        kind: Kind,
        name: String,
        title: String,
        fields: Vec<NewField>,
    },
    Set {
        user: String,
        item: String,
        new: NewField,
    },
    Unset {
        user: String,
        item: String,
        field: String,
    },
    Rename {
        user: String,
        item: String,
        title: String,
    },
    Name {
        user: String,
        title: String,
        name: String,
    },
    Remove {
        user: String,
        item: String,
    },
    /// Look into the export of another password manager. Nothing is stored.
    LookInto {
        user: String,
        path: PathBuf,
    },
    /// Store what was found there.
    BringIn {
        user: String,
        folders: bool,
    },
    /// Forget what was found there.
    Forget {
        user: String,
    },
    /// Hand secrets to the program that takes the place of the one asking.
    Run {
        user: String,
        plan: Plan,
    },
    Allow {
        user: String,
        name: String,
        action: Action,
    },
    Actions {
        user: String,
    },
    Disallow {
        user: String,
        name: String,
    },
    Perform {
        user: String,
        name: String,
    },
    Ask {
        user: String,
        wish: Wish,
        reason: String,
    },
    /// What became of a wish. A secret is given once.
    Outcome {
        id: u32,
    },
    Wishes {},
    Decide {
        id: u32,
        yes: bool,
        phrase: Secret,
    },
    History {},
}

#[derive(Debug, Deserialize, Serialize)]
pub struct OpenVault {
    pub user: String,
    pub minutes: u64,
    /// Whether this terminal may use it.
    pub here: bool,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Waiting {
    pub id: u32,
    pub user: String,
    pub text: String,
    pub assistant: String,
    pub reason: String,
    /// The name of a user that a person has to set up, if that is the wish.
    pub add_user: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Allowed {
    pub name: String,
    pub about: String,
    pub text: String,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "is", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Reply {
    /// It did not work, and why.
    No {
        why: String,
    },
    Done {
        text: String,
    },
    Status {
        open: Vec<OpenVault>,
        waiting: usize,
    },
    Items {
        items: Vec<Item>,
    },
    Item {
        item: Item,
    },
    Secret {
        text: Secret,
    },
    /// What an export has, and how many things in it are new.
    Found {
        text: String,
        new: usize,
    },
    /// Variables with their values, and the paths of files by their name.
    Ready {
        env: Vec<(String, Secret)>,
        files: Vec<(String, String)>,
    },
    Actions {
        actions: Vec<Allowed>,
    },
    Output {
        text: String,
        code: Option<i32>,
    },
    Asked {
        id: u32,
    },
    Undecided {},
    Wishes {
        wishes: Vec<Waiting>,
    },
    History {
        lines: Vec<String>,
    },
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

/// Memory of the right size at once: a buffer that grows leaves copies behind.
pub fn send(to: &mut impl Write, message: &impl Serialize) -> io::Result<()> {
    let mut length = Length(0);
    serde_json::to_writer(&mut length, message)?;
    if length.0 > MAX_MESSAGE {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut out = Zeroizing::new(Vec::with_capacity(4 + length.0));
    out.extend_from_slice(&u32::try_from(length.0).expect("checked").to_le_bytes());
    serde_json::to_writer(&mut *out, message)?;
    to.write_all(&out)?;
    to.flush()
}

/// `None` at the end, when the other side is gone.
pub fn receive<T: DeserializeOwned>(from: &mut impl Read) -> io::Result<Option<T>> {
    let mut length = [0; 4];
    match from.read_exact(&mut length) {
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        other => other?,
    }
    let length = u32::from_le_bytes(length) as usize;
    if length > MAX_MESSAGE {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Zeroizing::new(vec![0; length]);
    from.read_exact(&mut bytes)?;
    // The reason could repeat a secret, so it is left out.
    let message = serde_json::from_slice(&bytes);
    message
        .map(Some)
        .map_err(|_| io::ErrorKind::InvalidData.into())
}

/// The side that asks.
pub struct Link(UnixStream);

impl Link {
    /// `None` if nothing keeps a vault open.
    pub fn to(socket: &Path) -> Done<Option<Self>> {
        let Ok(stream) = UnixStream::connect(socket) else {
            return Ok(None);
        };
        // Nothing that is typed goes to a program of somebody else.
        let peer = rustix::net::sockopt::socket_peercred(&stream);
        match peer.is_ok_and(|peer| peer.uid == rustix::process::getuid()) {
            true => Ok(Some(Self(stream))),
            false => Err("Another user answers in the place of Vault. Nothing was sent.".into()),
        }
    }

    pub fn ask(&mut self, request: &Request) -> Done<Reply> {
        let gone = |_| "Vault does not answer. It may just have locked itself.".to_owned();
        send(&mut self.0, request).map_err(gone)?;
        match receive(&mut self.0).map_err(gone)? {
            Some(Reply::No { why }) => Err(why),
            Some(reply) => Ok(reply),
            None => Err(gone(io::ErrorKind::UnexpectedEof.into())),
        }
    }

    pub fn into_stream(self) -> UnixStream {
        self.0
    }
}
