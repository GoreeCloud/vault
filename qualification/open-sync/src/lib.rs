// SPDX-License-Identifier: GPL-3.0-only
//! Proposal: how sealed copies of a chamber travel through Open Sync.
//!
//! The server is not trusted with anything but keeping bytes. Every device
//! stores its own sealed copy and takes in everybody else's. There is nothing to queue: the chamber file is what
//! is waiting. Whatever the server loses, mixes up or brings back, the next
//! exchange repairs. See `docs/OPEN-SYNC-EXCHANGE.md`.

#![forbid(unsafe_code)]

mod pieces;

use goreecloud_vault_catalog::ChamberId;
use goreecloud_vault_chamber::anchor::Anchor;
use goreecloud_vault_chamber::live::{LiveChamber, LiveError, Received, Refusal};
use open_sync_core::auth::{AuthenticatedGateway, Authenticator, RequestError};
use open_sync_core::gateway::{GatewayError, StorageBackend};
use open_sync_core::{Collection, Error, MAX_BATCH, MAX_COLLECTION_EVENTS, MAX_PAGE, Operation};
use pieces::Records;

/// Changes that one reading takes in: all that Open Sync keeps, and many more
/// that others make meanwhile. Only a broken server goes on for longer.
const MAX_READ: usize = 1 << 16;
const ATTEMPTS: usize = 3;

/// Where the copies of one chamber are kept.
pub fn collection(chamber: ChamberId) -> Collection {
    Collection {
        app: "vault".into(),
        profile: format!("chamber-{}", chamber.get()),
        name: "copies".into(),
    }
}

#[derive(Debug, Default, Eq, PartialEq)]
pub struct Report {
    /// This device's present state is on the server.
    pub sent: bool,
    /// Copies under a key that this device does not know. The person must be
    /// asked, and nothing is sent until then. One of them may open with the new
    /// passphrase; the others may be a thief's junk.
    pub unknown: Vec<Vec<u8>>,
    /// Why other copies were left out. An ended key is normal after a loss.
    pub refused: Vec<Refusal>,
}

/// Why an exchange stopped. The chamber on this device is never harmed, and
/// keeps everything it had already taken in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Trouble {
    /// Not signed in, not approved, or removed.
    NotAllowed,
    /// No answer that can be relied on. Try again later.
    Unreachable,
    /// The server has no room for another record of this chamber. Trying again
    /// does not help.
    Full,
    /// The server answered something that cannot be right.
    Nonsense,
    /// The copies were read, but this device could not save.
    Chamber(LiveError),
}

enum Stop {
    /// Something moved on meanwhile, or the outcome is unknown. Look again.
    Again,
    For(Trouble),
}

impl From<Trouble> for Stop {
    fn from(trouble: Trouble) -> Self {
        Self::For(trouble)
    }
}

impl From<LiveError> for Stop {
    fn from(error: LiveError) -> Self {
        Self::For(Trouble::Chamber(error))
    }
}

impl From<RequestError> for Stop {
    fn from(error: RequestError) -> Self {
        use GatewayError as G;
        let RequestError::Gateway(error) = error else {
            return Self::For(match error {
                RequestError::IdentityUnavailable => Trouble::Unreachable,
                _ => Trouble::NotAllowed,
            });
        };
        match error {
            G::Denied | G::Backend(Error::Denied) => Trouble::NotAllowed.into(),
            // Closed for a recovery, or replaced by a newer server.
            G::Closed | G::Backend(Error::StaleEpoch) => Trouble::Unreachable.into(),
            G::Backend(Error::Capacity) => Trouble::Full.into(),
            G::StaleEpoch | G::StaleBatch | G::BootstrapRequired | G::InvalidCursor => Self::Again,
            G::Backend(
                Error::Conflict { .. }
                | Error::RetryTransaction
                | Error::BackendUncertain
                | Error::ReplayMismatch
                | Error::InvalidCursor,
            ) => Self::Again,
            G::InvalidInstance | G::AlreadyOpen | G::InvalidGrants | G::Backend(Error::Invalid) => {
                Trouble::Nonsense.into()
            }
        }
    }
}

/// Take in every copy on the server, then store this device's own.
///
/// Costs at most one change of this device's counter, and none without news.
pub fn exchange<A: Anchor, B: StorageBackend, I: Authenticator>(
    live: &mut LiveChamber<A>,
    gateway: &mut AuthenticatedGateway<B, I>,
    credentials: &I::Credentials,
    collection: &Collection,
) -> Result<Report, Trouble> {
    for _ in 0..ATTEMPTS {
        match once(live, gateway, credentials, collection) {
            Ok(report) => return Ok(report),
            Err(Stop::Again) => {}
            Err(Stop::For(trouble)) => return Err(trouble),
        }
    }
    Err(Trouble::Unreachable)
}

fn once<A: Anchor, B: StorageBackend, I: Authenticator>(
    live: &mut LiveChamber<A>,
    gateway: &mut AuthenticatedGateway<B, I>,
    credentials: &I::Credentials,
    collection: &Collection,
) -> Result<Report, Stop> {
    let epoch = gateway.epoch(credentials)?;
    let records = pull(gateway, credentials, collection)?;
    let copies = pieces::copies(&records);
    let mut report = Report::default();
    let answers = live.receive_all(&copies)?;
    for (copy, answer) in copies.into_iter().zip(answers) {
        match answer {
            Ok(Received::Combined | Received::ChooseAgain) => {}
            Ok(Received::AskForNewPassphrase) => report.unknown.push(copy),
            Err(why) => report.refused.push(why),
        }
    }
    let Some(copy) = live.copy()? else {
        return Ok(report);
    };
    let missing = pieces::missing(&records, &copy).ok_or(Trouble::Nonsense)?;
    for batch in missing.chunks(MAX_BATCH) {
        let receipts = gateway.push(credentials, epoch, collection, batch.to_vec())?;
        if receipts.len() != batch.len() {
            return Err(Trouble::Nonsense.into());
        }
    }
    report.sent = true;
    Ok(report)
}

/// The person says that nobody changed the passphrase: the copies in
/// [`Report::unknown`] are junk. They are removed from the server as well, or
/// the same question would come back at every exchange and this device would
/// never send again.
///
/// If the person was wrong, nothing is lost. Whoever did change it stores that
/// copy again at the next exchange.
pub fn nobody_changed_it<A: Anchor, B: StorageBackend, I: Authenticator>(
    live: &mut LiveChamber<A>,
    gateway: &mut AuthenticatedGateway<B, I>,
    credentials: &I::Credentials,
    collection: &Collection,
    unknown: &[Vec<u8>],
) -> Result<(), Trouble> {
    let mut remove = || -> Result<(), Stop> {
        let epoch = gateway.epoch(credentials)?;
        let records = pull(gateway, credentials, collection)?;
        for batch in pieces::removal(&records, unknown).chunks(MAX_BATCH) {
            gateway.push(credentials, epoch, collection, batch.to_vec())?;
        }
        Ok(())
    };
    for _ in 0..ATTEMPTS {
        match remove() {
            Ok(()) => return live.nobody_changed_it().map_err(Trouble::Chamber),
            Err(Stop::Again) => {}
            Err(Stop::For(trouble)) => return Err(trouble),
        }
    }
    Err(Trouble::Unreachable)
}

/// The latest state of every record, from the beginning. Open Sync gives out
/// positions that do not outlive the program, so there is nothing to go on from.
fn pull<B: StorageBackend, I: Authenticator>(
    gateway: &mut AuthenticatedGateway<B, I>,
    credentials: &I::Credentials,
    collection: &Collection,
) -> Result<Records, Stop> {
    gateway.begin_bootstrap(credentials, collection)?;
    let mut records = Records::new();
    let mut cursor = None;
    let mut read = 0;
    loop {
        let answer = gateway.pull(credentials, collection, cursor.as_ref(), MAX_PAGE)?;
        // Positions say nothing here. They are never reused and rise for ever.
        read += answer.page.events.len();
        for event in answer.page.events {
            let payload = match event.operation {
                Operation::Put(payload) => payload,
                Operation::Delete => Vec::new(),
            };
            records.insert(event.record, (event.revision, payload));
        }
        if records.len() > MAX_COLLECTION_EVENTS || read > MAX_READ {
            return Err(Trouble::Nonsense.into());
        }
        if !answer.page.has_more {
            gateway.acknowledge_bootstrap(credentials, collection, &answer.next)?;
            return Ok(records);
        }
        cursor = Some(answer.next);
    }
}
