// SPDX-License-Identifier: GPL-3.0-only
//! Vault's counter, kept by Keyring's counter service on the same computer.
//!
//! This only translates. The rules are Vault's and Keyring's, and both run the
//! same cases. What is not certain is passed on as "no trustworthy answer".
//! Vault then calls nothing saved, and looks again when the chamber is opened.
//!
//! No answer has a default: an answer that Keyring adds later does not compile
//! until somebody decides what it means here.

#![forbid(unsafe_code)]

use goreecloud_vault_chamber::anchor::{Anchor, AnchorError, Mark, StoreId, Wear};
use keyring_core::generation::{Mark as Kept, StoreLabel};
use keyring_counter_service::client::{Client, NoAnswer};
use keyring_counter_service::wire::{Answer, Request};
use std::path::Path;
use std::time::Duration;

/// Why the counter is of no use at the moment, to tell a person.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Trouble {
    /// Nobody listens. The service is not installed or not running.
    NotRunning,
    /// Another user than the expected one listens. It may be an attempt to pass
    /// off an old save as the newest. Nothing was asked.
    Impostor,
    /// Somebody listens but gave no answer. The service is busy or stuck, or
    /// this user is not on its list.
    Silent,
    /// The service answers, but cannot use its counter.
    NoCounter,
}

pub struct KeyringCounter(Client);

impl KeyringCounter {
    /// `folder` holds the service's socket, and `server` is the user that it
    /// must run as. Both belong to the set-up of this computer. Never take them
    /// from a chamber or from anything else that somebody could have replaced.
    pub fn new(folder: &Path, server: u32) -> Self {
        Self(Client::new(folder, server))
    }

    /// How long to wait for an answer. Whoever saves or opens waits as long.
    pub fn with_patience(mut self, patience: Duration) -> Self {
        self.0.patience = patience;
        self
    }

    /// Ask after a refusal that says the counter does not answer.
    pub fn trouble(&self) -> Option<Trouble> {
        match self.0.ask(Request::Wear) {
            Ok(Answer::Wear(..) | Answer::DoesNotWear) => None,
            Ok(_) => Some(Trouble::NoCounter),
            Err(NoAnswer::Unreachable) => Some(Trouble::NotRunning),
            Err(NoAnswer::WrongServer) => Some(Trouble::Impostor),
            Err(NoAnswer::Unclear) => Some(Trouble::Silent),
        }
    }

    fn ask(&self, request: Request) -> Result<Answer, AnchorError> {
        self.0.ask(request).map_err(|none| match none {
            // The first two are certain that nothing was changed. But the next
            // question would fail as well, so Vault could not go on either.
            NoAnswer::Unreachable | NoAnswer::WrongServer | NoAnswer::Unclear => {
                AnchorError::Unavailable
            }
        })
    }

    fn change(&self, request: Request) -> Result<(), AnchorError> {
        Err(match self.ask(request)? {
            Answer::Done => return Ok(()),
            answer => refusal(answer),
        })
    }
}

/// What an answer means if it is not the one that was hoped for.
fn refusal(answer: Answer) -> AnchorError {
    match answer {
        Answer::Unknown => AnchorError::Unknown,
        Answer::Exists => AnchorError::AlreadyRegistered,
        Answer::Conflict => AnchorError::Conflict,
        Answer::Full => AnchorError::Full,
        Answer::Exhausted => AnchorError::Exhausted,
        Answer::Later => AnchorError::Later,
        Answer::Unavailable | Answer::Bad => AnchorError::Unavailable,
        // Answers to another question. Nothing can be concluded from them.
        Answer::Done | Answer::Current(_) | Answer::Wear(..) | Answer::DoesNotWear => {
            AnchorError::Unavailable
        }
    }
}

fn kept(mark: Mark) -> Kept {
    let Mark { generation, save } = mark;
    Kept { generation, save }
}

impl Anchor for KeyringCounter {
    fn read(&self, store: &StoreId) -> Result<Option<Mark>, AnchorError> {
        match self.ask(Request::Read(StoreLabel(*store)))? {
            Answer::Current(Kept { generation, save }) => Ok(Some(Mark { generation, save })),
            Answer::Unknown => Ok(None),
            _ => Err(AnchorError::Unavailable),
        }
    }

    fn register(&mut self, store: &StoreId, first: Mark) -> Result<(), AnchorError> {
        self.change(Request::Register(StoreLabel(*store), kept(first)))
    }

    fn advance(&mut self, store: &StoreId, current: Mark, next: Mark) -> Result<(), AnchorError> {
        let store = StoreLabel(*store);
        self.change(Request::Advance(store, kept(current), kept(next)))
    }

    fn wear(&self) -> Result<Option<Wear>, AnchorError> {
        match self.ask(Request::Wear)? {
            Answer::Wear(left, warn) => Ok(Some(Wear { left, warn })),
            Answer::DoesNotWear => Ok(None),
            _ => Err(AnchorError::Unavailable),
        }
    }
}
