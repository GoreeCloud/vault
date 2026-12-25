// SPDX-License-Identifier: GPL-3.0-only
//! The calls of `com.goreecloud.vault.Bridge`.
//!
//! If anything goes wrong in here, Java gets an exception and the app ends. The
//! vault is then closed, which is the safe side.

use crate::message;
use goreecloud_vault_app::folder::Folder;
use goreecloud_vault_app::names::Names;
use goreecloud_vault_app::vault::{Boot, Device, Vault};
use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{JByteArray, JObject};
use jni::refs::Global;
use jni::sys::{jint, jlong};
use jni::{Env, EnvUnowned, JValue, JavaVM, jni_sig, jni_str};
use std::fmt;
use std::fs::File;
use std::os::fd::{FromRawFd, OwnedFd};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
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

/// The phone's place for keys. `Marks.kt` does what is asked and says how it went.
struct Phone {
    java: JavaVM,
    marks: Global<JObject<'static>>,
}

impl Phone {
    /// If Java does not answer, nobody knows what happened.
    fn ask<T>(&self, act: impl FnOnce(&mut Env) -> Result<T, Failed>) -> Option<T> {
        self.java.attach_current_thread(act).ok()
    }
}

impl Names for Phone {
    fn all(&self) -> Option<Vec<String>> {
        let bytes = self.ask(|env| {
            let answer = env.call_method(&self.marks, jni_str!("all"), jni_sig!("()[B"), &[]);
            let answer = env.cast_local::<JByteArray>(answer?.l()?)?;
            if answer.is_null() {
                return Err("Android did not say which keys there are.".into());
            }
            Ok(env.convert_byte_array(&answer)?)
        })?;
        let names = String::from_utf8(bytes).ok()?;
        Some(names.lines().map(str::to_owned).collect())
    }

    fn make(&self, name: &str) -> bool {
        let made = self.ask(|env| {
            let name = env.byte_array_from_slice(name.as_bytes())?;
            let name = [JValue::Object(&name)];
            let made = env.call_method(&self.marks, jni_str!("make"), jni_sig!("([B)Z"), &name);
            Ok(made?.z()?)
        });
        made == Some(true)
    }

    fn remove(&self, name: &str) -> bool {
        let gone = self.ask(|env| {
            let name = env.byte_array_from_slice(name.as_bytes())?;
            let name = [JValue::Object(&name)];
            let gone = env.call_method(&self.marks, jni_str!("remove"), jni_sig!("([B)Z"), &name);
            Ok(gone?.z()?)
        });
        gone == Some(true)
    }
}

static VAULT: Mutex<Option<Vault>> = Mutex::new(None);
/// Seconds since the phone was started. Android tells it with every message.
static UP: AtomicU64 = AtomicU64::new(0);

fn clock() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |time| time.as_secs())
}

fn open(folder: &[u8], starts: jlong, phone: Phone) -> Result<(), Failed> {
    let folder = std::str::from_utf8(folder).map_err(|_| "That is not a folder.")?;
    let phone: Arc<dyn Names> = Arc::new(phone);
    let folder = Folder::open_with(Path::new(folder), Some(phone)).map_err(Failed)?;
    let mut vault = Vault::new(folder, Arc::new(clock), Device::Phone);
    // A phone that does not say this could be restarted without being noticed.
    if let Ok(count) = u64::try_from(starts) {
        let up = Arc::new(|| UP.load(Ordering::Relaxed));
        vault = vault.with_finger(Boot { count, up });
    }
    *VAULT.lock().map_err(|_| "Vault stopped earlier.")? = Some(vault);
    Ok(())
}

fn with<T>(up: jlong, act: impl FnOnce(&mut Vault) -> T) -> Result<T, Failed> {
    UP.store(u64::try_from(up).unwrap_or(u64::MAX), Ordering::Relaxed);
    let mut vault = VAULT.lock().map_err(|_| "Vault stopped earlier.")?;
    Ok(act(vault.as_mut().ok_or("There is no vault yet.")?))
}

// SAFETY: the name belongs to this package and class alone, and the arguments
// are what `external fun open(folder: ByteArray, starts: Long, marks: Marks)`
// passes. The `jni` crate stops a panic from leaving Rust.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "system" fn Java_com_goreecloud_vault_Bridge_open<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    folder: JByteArray<'local>,
    starts: jlong,
    marks: JObject<'local>,
) {
    let done = env.with_env(|env: &mut Env| -> Result<(), Failed> {
        let phone = Phone {
            java: env.get_java_vm()?,
            marks: env.new_global_ref(&marks)?,
        };
        open(&env.convert_byte_array(&folder)?, starts, phone)
    });
    done.resolve::<ThrowRuntimeExAndDefault>();
}

// SAFETY: as above, for `external fun ask(message: ByteArray, up: Long): ByteArray`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "system" fn Java_com_goreecloud_vault_Bridge_ask<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    message: JByteArray<'local>,
    up: jlong,
) -> JByteArray<'local> {
    let answer = env.with_env(|env: &mut Env| -> Result<_, Failed> {
        let message = Zeroizing::new(env.convert_byte_array(&message)?);
        let answer = with(up, |vault| message::answer(vault, &message))??;
        Ok(env.byte_array_from_slice(&answer)?)
    });
    answer.resolve::<ThrowRuntimeExAndDefault>()
}

// SAFETY: as above, for `external fun lookInto(file: Int, up: Long): ByteArray`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "system" fn Java_com_goreecloud_vault_Bridge_lookInto<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    file: jint,
    up: jlong,
) -> JByteArray<'local> {
    let answer = env.with_env(|env: &mut Env| -> Result<_, Failed> {
        if file < 0 {
            return Err("That is not a file.".into());
        }
        // SAFETY: Java took this number out of its own object with `detachFd`,
        // so nobody else closes it.
        let file = File::from(unsafe { OwnedFd::from_raw_fd(file) });
        let answer = with(up, |vault| message::look_into(vault, file))??;
        Ok(env.byte_array_from_slice(&answer)?)
    });
    answer.resolve::<ThrowRuntimeExAndDefault>()
}
