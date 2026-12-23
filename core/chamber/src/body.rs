// SPDX-License-Identifier: GPL-3.0-only
//! Everything that is sealed, and its only accepted byte encoding.
//!
//! Besides the contents, that is what the key says about itself, which devices
//! there are, and what this device still has to settle before it may send a copy. The bytes are
//! specified in `docs/CHAMBER-FORMAT.md`.

use crate::contents::{Contents, ItemId, MAX_ITEMS, MAX_PAYLOAD, SaveLabel, Value};
use crate::roster::{DeviceName, Entry, Roster};
use crate::unlock::{Ended, EndedKey, KeyLabel, Lock};
use goreecloud_vault_catalog::RecordKind;
use std::collections::{BTreeMap, BTreeSet};
use zeroize::Zeroizing;

pub const MAX_BODY: usize = 1 << 26;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidBody;

/// Another current key of this chamber: the passphrase was changed on two
/// devices at once. The next change must end this one too.
#[derive(Clone, Eq, PartialEq)]
pub(crate) struct Other {
    pub lock: Lock,
    pub ended: Ended,
}

/// What one save holds, apart from the key.
#[derive(Clone, Default, Eq, PartialEq)]
pub struct Body {
    pub contents: Contents,
    pub(crate) devices: Roster,
    /// A copy under an unknown key was seen, and nobody has explained it yet.
    pub(crate) asking: bool,
    pub(crate) others: BTreeMap<KeyLabel, Other>,
}

impl From<Contents> for Body {
    fn from(contents: Contents) -> Self {
        Self {
            contents,
            ..Self::default()
        }
    }
}

/// Storage codes. Never renumber or reuse one; add new kinds at the end.
fn code(kind: RecordKind) -> u64 {
    match kind {
        RecordKind::Password => 1,
        RecordKind::Passkey => 2,
        RecordKind::Totp => 3,
        RecordKind::Hotp => 4,
        RecordKind::RecoveryCode => 5,
        RecordKind::SecureNote => 6,
        RecordKind::Username => 7,
        RecordKind::Pin => 8,
        RecordKind::SshKey => 9,
        RecordKind::ApiKey => 10,
        RecordKind::AccessToken => 11,
        RecordKind::OAuthCredential => 12,
        RecordKind::WebhookSecret => 13,
        RecordKind::DatabaseCredential => 14,
        RecordKind::VpnCredential => 15,
        RecordKind::ServiceAccount => 16,
        RecordKind::SigningKey => 17,
        RecordKind::EncryptionKey => 18,
        RecordKind::Certificate => 19,
        RecordKind::RecoveryKey => 20,
        RecordKind::IdentityDocument => 21,
        RecordKind::PaymentRecord => 22,
        RecordKind::SoftwareLicense => 23,
        RecordKind::CustomRecord => 24,
    }
}

impl Body {
    /// Whether anything must be settled before a copy may be sent.
    pub(crate) fn is_settled(&self) -> bool {
        !self.asking && self.others.is_empty()
    }

    /// Whether this can be sealed under a key with this label and history: no
    /// key ends itself, and none of the current keys ends another.
    fn is_sound(&self, label: &KeyLabel, ended: &Ended) -> bool {
        let current = || self.others.keys().chain([label]);
        let histories = || self.others.values().map(|o| &o.ended).chain([ended]);
        self.contents.is_sound()
            && self.devices.0.len() <= MAX_ITEMS
            && !self.others.contains_key(label)
            && histories().all(|ended| !current().any(|label| ended.contains_key(label)))
    }

    pub(crate) fn encode(
        &self,
        label: &KeyLabel,
        ended: &Ended,
    ) -> Result<Zeroizing<Vec<u8>>, InvalidBody> {
        if !self.is_sound(label, ended) {
            return Err(InvalidBody);
        }
        // Measured first: a growing buffer would leave plaintext copies behind.
        let mut size = 0;
        self.write(ended, &mut |bytes| size += bytes.len());
        if size > MAX_BODY {
            return Err(InvalidBody);
        }
        let mut out = Zeroizing::new(Vec::with_capacity(size));
        self.write(ended, &mut |bytes| out.extend_from_slice(bytes));
        Ok(out)
    }

    fn write(&self, ended: &Ended, out: &mut dyn FnMut(&[u8])) {
        let mut out = Writer(out);
        out.ended(ended);
        out.number(self.asking.into());
        out.count(self.others.len());
        for (label, other) in &self.others {
            out.bytes(label);
            out.bytes(&other.lock.0);
            out.ended(&other.ended);
        }
        let Contents {
            saves,
            items,
            links,
            names,
        } = &self.contents;
        out.saves(saves);
        out.count(items.len());
        for (id, values) in items {
            out.id(id);
            out.count(values.len());
            for (save, value) in values {
                out.bytes(&save.0);
                out.number(code(value.kind));
                out.number(value.exposed.into());
                out.sized(&value.payload);
            }
        }
        out.count(links.len());
        for ((a, b), saves) in links {
            out.id(a);
            out.id(b);
            out.saves(saves);
        }
        out.count(names.len());
        for (name, given) in names {
            out.sized(name.as_bytes());
            out.count(given.len());
            for (id, retired) in given {
                out.id(id);
                out.number((*retired).into());
            }
        }
        out.count(self.devices.0.len());
        for (store, entry) in &self.devices.0 {
            out.bytes(store);
            out.number(entry.count);
            out.number(entry.gone.into());
            out.number(entry.at);
            out.bytes(&entry.key);
            out.sized(entry.name.as_str().as_bytes());
        }
    }

    /// Accept only bytes that [`Body::encode`] could have produced for a key
    /// with this label. Also returns the key's history.
    pub(crate) fn decode(bytes: &[u8], label: &KeyLabel) -> Result<(Ended, Self), InvalidBody> {
        let mut reader = Reader(bytes);
        let (ended, body) = reader.body().ok_or(InvalidBody)?;
        let sound = reader.0.is_empty() && body.is_sound(label, &ended);
        sound.then_some((ended, body)).ok_or(InvalidBody)
    }
}

struct Writer<'a>(&'a mut dyn FnMut(&[u8]));

impl Writer<'_> {
    fn bytes(&mut self, bytes: &[u8]) {
        (self.0)(bytes);
    }

    fn number(&mut self, number: u64) {
        self.bytes(&number.to_be_bytes());
    }

    fn count(&mut self, count: usize) {
        self.number(count as u64);
    }

    fn sized(&mut self, bytes: &[u8]) {
        self.count(bytes.len());
        self.bytes(bytes);
    }

    fn id(&mut self, id: &ItemId) {
        self.bytes(&id.save.0);
        self.number(id.index.into());
    }

    fn saves(&mut self, saves: &BTreeSet<SaveLabel>) {
        self.count(saves.len());
        saves.iter().for_each(|save| self.bytes(&save.0));
    }

    fn ended(&mut self, ended: &Ended) {
        self.count(ended.len());
        for (label, key) in ended {
            self.bytes(label);
            self.bytes(&key.lock.0);
            self.number(key.lost.into());
        }
    }
}

/// Reads authenticated bytes, and still trusts no count or length in them.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn fixed<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.0.split_first_chunk()?;
        self.0 = rest;
        Some(*head)
    }

    fn number(&mut self) -> Option<u64> {
        self.fixed().map(u64::from_be_bytes)
    }

    fn flag(&mut self) -> Option<bool> {
        match self.number()? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }

    fn sized(&mut self) -> Option<&'a [u8]> {
        let length = usize::try_from(self.number()?).ok()?;
        let (head, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        (length <= MAX_PAYLOAD).then_some(head)
    }

    fn save(&mut self) -> Option<SaveLabel> {
        self.fixed().map(SaveLabel)
    }

    fn id(&mut self) -> Option<ItemId> {
        Some(ItemId {
            save: self.save()?,
            index: self.number()?.try_into().ok()?,
        })
    }

    /// Every list is strictly ascending, so that equal contents have equal
    /// bytes. Entries are read one at a time: a false count reserves nothing.
    fn list<K: Ord, V>(
        &mut self,
        mut entry: impl FnMut(&mut Self) -> Option<(K, V)>,
    ) -> Option<BTreeMap<K, V>> {
        let mut found = BTreeMap::new();
        for _ in 0..self.number()? {
            let (key, value) = entry(self)?;
            if found.last_key_value().is_some_and(|(last, _)| *last >= key) {
                return None;
            }
            found.insert(key, value);
        }
        Some(found)
    }

    fn saves(&mut self) -> Option<BTreeSet<SaveLabel>> {
        let found = self.list(|r| Some((r.save()?, ())))?;
        Some(found.into_keys().collect())
    }

    fn ended(&mut self) -> Option<Ended> {
        self.list(|r| {
            let label = r.fixed()?;
            let lock = Lock(r.fixed()?);
            let lost = r.flag()?;
            Some((label, EndedKey { lock, lost }))
        })
    }

    fn value(&mut self) -> Option<Value> {
        let wanted = self.number()?;
        Some(Value {
            kind: RecordKind::ALL.into_iter().find(|&k| code(k) == wanted)?,
            exposed: self.flag()?,
            payload: Zeroizing::new(self.sized()?.to_vec()),
        })
    }

    fn contents(&mut self) -> Option<Contents> {
        Some(Contents {
            saves: self.saves()?,
            items: self.list(|r| Some((r.id()?, r.list(|r| Some((r.save()?, r.value()?)))?)))?,
            links: self.list(|r| Some(((r.id()?, r.id()?), r.saves()?)))?,
            names: self.list(|r| {
                let name = str::from_utf8(r.sized()?).ok()?.to_owned();
                Some((name, r.list(|r| Some((r.id()?, r.flag()?)))?))
            })?,
        })
    }

    fn devices(&mut self) -> Option<Roster> {
        let found = self.list(|r| {
            let store = r.fixed()?;
            let entry = Entry {
                count: r.number()?,
                gone: r.flag()?,
                at: r.number()?,
                key: r.fixed()?,
                name: DeviceName::new(str::from_utf8(r.sized()?).ok()?)?,
            };
            Some((store, entry))
        })?;
        Some(Roster(found))
    }

    fn body(&mut self) -> Option<(Ended, Body)> {
        let ended = self.ended()?;
        let asking = self.flag()?;
        let others = self.list(|r| {
            let label = r.fixed()?;
            let lock = Lock(r.fixed()?);
            let ended = r.ended()?;
            Some((label, Other { lock, ended }))
        })?;
        let contents = self.contents()?;
        let body = Body {
            contents,
            devices: self.devices()?,
            asking,
            others,
        };
        Some((ended, body))
    }
}

#[cfg(test)]
mod tests;
