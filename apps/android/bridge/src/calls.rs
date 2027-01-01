// SPDX-License-Identifier: GPL-3.0-only
//! The calls of `com.goreecloud.vault.Bridge`.
//!
//! If anything goes wrong in here, Java gets an exception and the app ends. The
//! vault is then closed, which is the safe side.

use crate::message;
use goreecloud_vault_app::codes::find;
use goreecloud_vault_app::folder::Folder;
use goreecloud_vault_app::names::Names;
use goreecloud_vault_app::vault::{Boot, Device, DeviceKeys, This, Vault};
use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{JByteArray, JObject};
use jni::refs::Global;
use jni::strings::JNIStr;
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

/// The phone's place for keys, as `Marks.kt` or `Keys.kt` reaches it. They do what
/// is asked and say how it went.
struct Phone {
    java: JavaVM,
    there: Global<JObject<'static>>,
}

impl Phone {
    /// If Java does not answer, nobody knows what happened.
    fn ask<T>(&self, act: impl FnOnce(&mut Env) -> Result<T, Failed>) -> Option<T> {
        self.java.attach_current_thread(act).ok()
    }
}

impl Phone {
    /// Call something that takes bytes and gives bytes. `None` if it gave none.
    fn bytes(&self, what: &'static JNIStr, with: &[&[u8]]) -> Option<Vec<u8>> {
        self.ask(|env| {
            let with = with.iter().map(|bytes| env.byte_array_from_slice(bytes));
            let with = with.collect::<Result<Vec<_>, _>>()?;
            let given: Vec<_> = with.iter().map(|bytes| JValue::Object(bytes)).collect();
            let answer = match given.len() {
                0 => env.call_method(&self.there, what, jni_sig!("()[B"), &given),
                1 => env.call_method(&self.there, what, jni_sig!("([B)[B"), &given),
                _ => env.call_method(&self.there, what, jni_sig!("([B[B)[B"), &given),
            };
            let answer = env.cast_local::<JByteArray>(answer?.l()?)?;
            if answer.is_null() {
                return Err("The phone's place for keys gave no answer.".into());
            }
            Ok(env.convert_byte_array(&answer)?)
        })
    }

    fn does(&self, what: &'static JNIStr, name: &str) -> bool {
        let done = self.ask(|env| {
            let name = env.byte_array_from_slice(name.as_bytes())?;
            let name = [JValue::Object(&name)];
            let done = env.call_method(&self.there, what, jni_sig!("([B)Z"), &name);
            Ok(done?.z()?)
        });
        done == Some(true)
    }
}

impl Names for Phone {
    fn all(&self) -> Option<Vec<String>> {
        let names = String::from_utf8(self.bytes(jni_str!("all"), &[])?).ok()?;
        Some(names.lines().map(str::to_owned).collect())
    }

    fn make(&self, name: &str) -> bool {
        self.does(jni_str!("make"), name)
    }

    fn remove(&self, name: &str) -> bool {
        self.does(jni_str!("remove"), name)
    }
}

fn hex(id: &[u8]) -> String {
    id.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    let pairs = text.as_bytes().chunks(2);
    let byte = |pair: &[u8]| u8::from_str_radix(str::from_utf8(pair).ok()?, 16).ok();
    let id: Vec<_> = pairs.map(byte).collect::<Option<_>>()?;
    // Whatever Vault would have written differently is none of its names.
    (hex(&id) == text).then_some(id)
}

impl DeviceKeys for Phone {
    fn all(&self) -> Option<Vec<Vec<u8>>> {
        let names = String::from_utf8(self.bytes(jni_str!("all"), &[])?).ok()?;
        Some(names.lines().filter_map(unhex).collect())
    }

    fn public(&self, id: &[u8]) -> Option<[u8; 65]> {
        let public = self.bytes(jni_str!("public"), &[hex(id).as_bytes()])?;
        public.try_into().ok()
    }

    fn sign(&self, id: &[u8], message: &[u8]) -> Option<Vec<u8>> {
        self.bytes(jni_str!("sign"), &[hex(id).as_bytes(), message])
    }

    fn remove(&self, id: &[u8]) -> bool {
        self.does(jni_str!("remove"), &hex(id))
    }
}

static VAULT: Mutex<Option<Vault>> = Mutex::new(None);
/// Seconds since the phone was started. Android tells it with every message.
static UP: AtomicU64 = AtomicU64::new(0);

fn clock() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |time| time.as_secs())
}

fn open(
    folder: &[u8],
    starts: jlong,
    marks: Phone,
    keys: Phone,
    name: Vec<u8>,
) -> Result<(), Failed> {
    let folder = std::str::from_utf8(folder).map_err(|_| "That is not a folder.")?;
    let marks: Arc<dyn Names> = Arc::new(marks);
    let folder = Folder::open_with(Path::new(folder), Some(marks)).map_err(Failed)?;
    let mut vault = Vault::new(folder, Arc::new(clock), Device::Phone);
    // A phone that does not say this could be restarted without being noticed.
    if let Ok(count) = u64::try_from(starts) {
        let up = Arc::new(|| UP.load(Ordering::Relaxed));
        vault = vault.with_finger(Boot { count, up });
    }
    vault.is_on(This {
        name: String::from_utf8_lossy(&name).into_owned(),
        ..This::default()
    });
    let vault = vault.with_keys(Arc::new(keys)).with_codes();
    *VAULT.lock().map_err(|_| "Vault stopped earlier.")? = Some(vault);
    Ok(())
}

fn with<T>(up: jlong, act: impl FnOnce(&mut Vault) -> T) -> Result<T, Failed> {
    UP.store(u64::try_from(up).unwrap_or(u64::MAX), Ordering::Relaxed);
    let mut vault = VAULT.lock().map_err(|_| "Vault stopped earlier.")?;
    Ok(act(vault.as_mut().ok_or("There is no vault yet.")?))
}

// SAFETY: the name belongs to this package and class alone, and the arguments
// are what `external fun open(folder: ByteArray, starts: Long, marks: Marks,
// keys: Keys, name: ByteArray)` passes. The `jni` crate stops a panic from leaving Rust.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "system" fn Java_com_goreecloud_vault_Bridge_open<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    folder: JByteArray<'local>,
    starts: jlong,
    marks: JObject<'local>,
    keys: JObject<'local>,
    name: JByteArray<'local>,
) {
    let done = env.with_env(|env: &mut Env| -> Result<(), Failed> {
        let phone = |there: &JObject<'local>| -> Result<_, Failed> {
            Ok(Phone {
                java: env.get_java_vm()?,
                there: env.new_global_ref(there)?,
            })
        };
        let (marks, keys) = (phone(&marks)?, phone(&keys)?);
        let folder = env.convert_byte_array(&folder)?;
        open(&folder, starts, marks, keys, env.convert_byte_array(&name)?)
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

// SAFETY: as above, for `external fun find(wide: Int, grey: ByteArray): ByteArray`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "system" fn Java_com_goreecloud_vault_Bridge_find<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    wide: jint,
    grey: JByteArray<'local>,
) -> JByteArray<'local> {
    let answer = env.with_env(|env: &mut Env| -> Result<_, Failed> {
        // It can show a key, like everything that comes out of it.
        let grey = Zeroizing::new(env.convert_byte_array(&grey)?);
        let wide = usize::try_from(wide).unwrap_or(0).max(1);
        let text = find(wide, grey.len() / wide, &grey).unwrap_or_default();
        Ok(env.byte_array_from_slice(text.as_bytes())?)
    });
    answer.resolve::<ThrowRuntimeExAndDefault>()
}
