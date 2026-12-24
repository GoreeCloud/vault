// SPDX-License-Identifier: GPL-3.0-only
//! The two calls of `com.goreecloud.vault.Bridge`.
//!
//! If anything goes wrong in here, Java gets an exception and the app ends. The
//! vault is then closed, which is the safe side.

use crate::message;
use goreecloud_vault_app::folder::Folder;
use goreecloud_vault_app::vault::{Device, Vault};
use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{JByteArray, JObject};
use jni::{Env, EnvUnowned};
use std::fmt;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use zeroize::Zeroizing;

/// What Java is told. It never repeats a message, which could hold a secret.
#[derive(Debug)]
struct Failed(String);

impl fmt::Display for Failed {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Failed {}

impl From<jni::errors::Error> for Failed {
    fn from(error: jni::errors::Error) -> Self {
        Self(error.to_string())
    }
}

impl From<&str> for Failed {
    fn from(why: &str) -> Self {
        Self(why.into())
    }
}

static VAULT: Mutex<Option<Vault>> = Mutex::new(None);

fn clock() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |time| time.as_secs())
}

fn open(folder: &[u8]) -> Result<(), Failed> {
    let folder = std::str::from_utf8(folder).map_err(|_| "That is not a folder.")?;
    let folder = Folder::open(Path::new(folder)).map_err(Failed)?;
    let vault = Vault::new(folder, Arc::new(clock), Device::Phone);
    *VAULT.lock().map_err(|_| "Vault stopped earlier.")? = Some(vault);
    Ok(())
}

fn ask(text: &[u8]) -> Result<Zeroizing<Vec<u8>>, Failed> {
    let mut vault = VAULT.lock().map_err(|_| "Vault stopped earlier.")?;
    let vault = vault.as_mut().ok_or("There is no vault yet.")?;
    Ok(message::answer(vault, text)?)
}

// SAFETY: the name belongs to this package and class alone, and the arguments
// are what `external fun open(folder: ByteArray)` passes. The `jni` crate stops a
// panic from leaving Rust.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "system" fn Java_com_goreecloud_vault_Bridge_open<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    folder: JByteArray<'local>,
) {
    let done = env.with_env(|env: &mut Env| -> Result<(), Failed> {
        open(&env.convert_byte_array(&folder)?)
    });
    done.resolve::<ThrowRuntimeExAndDefault>();
}

// SAFETY: as above, for `external fun ask(message: ByteArray): ByteArray`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "system" fn Java_com_goreecloud_vault_Bridge_ask<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    message: JByteArray<'local>,
) -> JByteArray<'local> {
    let answer = env.with_env(|env: &mut Env| -> Result<_, Failed> {
        let message = Zeroizing::new(env.convert_byte_array(&message)?);
        Ok(env.byte_array_from_slice(&ask(&message)?)?)
    });
    answer.resolve::<ThrowRuntimeExAndDefault>()
}
