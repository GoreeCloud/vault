// SPDX-License-Identifier: GPL-3.0-only
//! Making SSH keys.

use crate::vault::Secret;
use ssh_key::private::{Ed25519Keypair, KeypairData, PrivateKey};
use ssh_key::{HashAlg, LineEnding, PublicKey};

/// A new Ed25519 key: the private part as OpenSSH stores it, and the public one.
pub fn make(comment: &str) -> Result<(Secret, String), String> {
    let mut seed = zeroize::Zeroizing::new([0; 32]);
    getrandom::fill(&mut *seed).map_err(|_| "There is no randomness to be had now.")?;
    let pair = KeypairData::from(Ed25519Keypair::from_seed(&seed));
    let odd = |error: ssh_key::Error| format!("The key could not be made: {error}.");
    let key = PrivateKey::new(pair, comment).map_err(odd)?;
    let private = key.to_openssh(LineEnding::LF).map_err(odd)?;
    let public = key.public_key().to_openssh().map_err(odd)?;
    Ok((private, public))
}

/// How `ssh` names a public key, such as `SHA256:…`.
pub fn fingerprint(public: &str) -> Option<String> {
    let key = PublicKey::from_openssh(public).ok()?;
    Some(key.fingerprint(HashAlg::Sha256).to_string())
}
