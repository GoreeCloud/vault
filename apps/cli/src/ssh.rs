// SPDX-License-Identifier: GPL-3.0-only
//! SSH keys: making them, and signing with them for `ssh` and `git` without
//! giving them away. Only what those need of the agent protocol
//! (draft-ietf-sshm-ssh-agent): naming the keys, and signing.

use crate::Done;
use goreecloud_vault_app::vault::Secret;
use ssh_key::private::{Ed25519Keypair, KeypairData, PrivateKey};
use ssh_key::{LineEnding, PublicKey};
use ssh_key::public::KeyData;

const FAILURE: u8 = 5;
const NAME_THEM: u8 = 11;
const NAMES: u8 = 12;
const SIGN: u8 = 13;
const SIGNED: u8 = 14;
/// Longer than anything that has to be signed.
pub const MAX_MESSAGE: usize = 256 * 1024;

/// A new Ed25519 key: the private part as OpenSSH stores it, and the public one.
pub fn make(comment: &str) -> Done<(Secret, String)> {
    let mut seed = zeroize::Zeroizing::new([0; 32]);
    getrandom::fill(&mut *seed).map_err(|_| "There is no randomness to be had now.")?;
    let pair = KeypairData::from(Ed25519Keypair::from_seed(&seed));
    let odd = |error: ssh_key::Error| format!("The key could not be made: {error}.");
    let key = PrivateKey::new(pair, comment).map_err(odd)?;
    let private = key.to_openssh(LineEnding::LF).map_err(odd)?;
    let public = key.public_key().to_openssh().map_err(odd)?;
    Ok((private, public))
}

pub fn read(private: &str) -> Done<PrivateKey> {
    let key = PrivateKey::from_openssh(private);
    key.map_err(|_| "This is not an SSH key that Vault can use. It uses Ed25519 keys.".into())
}

fn put(out: &mut Vec<u8>, bytes: &[u8]) {
    let length = u32::try_from(bytes.len()).expect("far smaller");
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(bytes);
}

fn take<'a>(rest: &mut &'a [u8]) -> Option<&'a [u8]> {
    let (length, after) = rest.split_first_chunk::<4>()?;
    let (bytes, after) = after.split_at_checked(u32::from_be_bytes(*length) as usize)?;
    *rest = after;
    Some(bytes)
}

fn blob(key: &PublicKey) -> Option<Vec<u8>> {
    let KeyData::Ed25519(public) = key.key_data() else {
        return None;
    };
    let mut out = Vec::new();
    put(&mut out, b"ssh-ed25519");
    put(&mut out, public.as_ref());
    Some(out)
}

fn signed(keys: &[PrivateKey], mut rest: &[u8]) -> Option<Vec<u8>> {
    let (wanted, data) = (take(&mut rest)?, take(&mut rest)?);
    let mut fits = keys.iter().filter(|key| blob(key.public_key()).as_deref() == Some(wanted));
    let KeypairData::Ed25519(pair) = fits.next()?.key_data() else {
        return None;
    };
    let signature: ssh_key::Signature = ssh_key::private::KeypairData::Ed25519(pair.clone())
        .try_signed(data)?;
    let mut inner = Vec::new();
    put(&mut inner, b"ssh-ed25519");
    put(&mut inner, signature.as_bytes());
    let mut out = vec![SIGNED];
    put(&mut out, &inner);
    Some(out)
}

trait TrySigned {
    fn try_signed(&self, data: &[u8]) -> Option<ssh_key::Signature>;
}

impl TrySigned for KeypairData {
    fn try_signed(&self, data: &[u8]) -> Option<ssh_key::Signature> {
        ssh_key::signature::Signer::try_sign(self, data).ok()
    }
}

/// The answer to one message of the agent protocol, both without their length.
pub fn answer(keys: &[PrivateKey], message: &[u8]) -> Vec<u8> {
    match message.split_first() {
        Some((&NAME_THEM, [])) => {
            let blobs: Vec<_> = keys
                .iter()
                .filter_map(|key| Some((blob(key.public_key())?, key.comment().to_string())))
                .collect();
            let mut out = vec![NAMES];
            out.extend_from_slice(&u32::try_from(blobs.len()).expect("few").to_be_bytes());
            for (blob, comment) in &blobs {
                put(&mut out, blob);
                put(&mut out, comment.as_bytes());
            }
            out
        }
        Some((&SIGN, rest)) => signed(keys, rest).unwrap_or(vec![FAILURE]),
        _ => vec![FAILURE],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_key_can_be_read_again() {
        let (private, public) = make("made up").unwrap();
        assert!(private.starts_with("-----BEGIN OPENSSH PRIVATE KEY-----\n"));
        assert!(public.starts_with("ssh-ed25519 AAAA") && public.ends_with(" made up"));
        let key = read(&private).unwrap();
        assert_eq!(key.public_key().to_openssh().unwrap(), public);
        assert_ne!(make("made up").unwrap().1, public);
        assert!(read("nonsense").is_err());
    }

    #[test]
    fn signs_only_with_its_own_keys() {
        let key = |n: &str| read(&make(n).unwrap().0).unwrap();
        let (mine, other) = (key("mine"), key("other"));
        let keys = [mine.clone()];
        let names = answer(&keys, &[NAME_THEM]);
        assert_eq!(names[..5], [NAMES, 0, 0, 0, 1]);
        assert!(names.ends_with(b"mine"));
        let ask = |key: &PrivateKey| {
            let mut message = vec![SIGN];
            put(&mut message, &blob(key.public_key()).unwrap());
            put(&mut message, b"data");
            message.extend_from_slice(&[0; 4]);
            message
        };
        let good = answer(&keys, &ask(&mine));
        assert_eq!((good[0], good.len()), (SIGNED, 1 + 4 + 4 + 11 + 4 + 64));
        assert_eq!(answer(&keys, &ask(&other)), [FAILURE]);
        for cut in 1..ask(&mine).len() - 4 {
            assert_eq!(answer(&keys, &ask(&mine)[..cut]), [FAILURE], "{cut}");
        }
        // Adding, removing and locking are not for others.
        for kind in (0..=255).filter(|kind| ![NAME_THEM, SIGN].contains(kind)) {
            assert_eq!(answer(&keys, &[kind, 0]), [FAILURE]);
        }
        assert_eq!(answer(&keys, &[]), [FAILURE]);
    }
}
