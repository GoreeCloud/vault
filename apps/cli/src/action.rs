// SPDX-License-Identifier: GPL-3.0-only
//! Programs and the secrets that they get: for one that a person starts, and for
//! an action that a person allowed to assistants.

use crate::project::{Plan, Source, Wanted, fill};
use crate::{Done, ssh};
use goreecloud_vault_app::vault::Secret;
use rustix::process::{Pid, Signal, kill_process_group};
use serde::{Deserialize, Serialize};
use std::fs::{DirBuilder, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What an assistant may start. It decides nothing about it, so it cannot make
/// the program send the secrets somewhere else.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Action {
    pub about: String,
    pub plan: Plan,
    pub program: Vec<String>,
    pub folder: PathBuf,
}

const MAX_OUTPUT: usize = 64 * 1024;
const MAX_TIME: Duration = Duration::from_secs(600);

type Keys = Arc<Mutex<Vec<ssh_key::PrivateKey>>>;

/// Files and keys that a program may use until it ends.
pub struct Running {
    folder: Mutex<Option<PathBuf>>,
    keys: Keys,
    ended: Arc<AtomicBool>,
}

impl Running {
    /// Take away everything that can still be taken away. What the program was
    /// already told stays with it.
    pub fn end(&self) {
        self.ended.store(true, Ordering::SeqCst);
        if let Ok(mut keys) = self.keys.lock() {
            keys.clear();
        }
        let folder = self.folder.lock().ok().and_then(|mut folder| folder.take());
        if let Some(folder) = folder {
            let _ = std::fs::remove_dir_all(folder);
        }
    }

    pub fn ended(&self) -> bool {
        self.ended.load(Ordering::SeqCst)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.end();
    }
}

pub struct Ready {
    pub env: Vec<(String, Secret)>,
    pub files: Vec<(String, String)>,
    /// Everything secret that the program can now know.
    pub secrets: Vec<Secret>,
    pub running: Arc<Running>,
}

/// At the start of the name of every folder for one program.
pub const RUN: &str = "run-";

struct Shelf {
    base: PathBuf,
    folder: Option<PathBuf>,
    count: u32,
}

impl Shelf {
    fn folder(&mut self) -> Done<PathBuf> {
        if let Some(folder) = &self.folder {
            return Ok(folder.clone());
        }
        let mut name = [0; 16];
        getrandom::fill(&mut name).map_err(|_| "There is no randomness to be had now.")?;
        let name: String = name.iter().map(|byte| format!("{byte:02x}")).collect();
        let folder = self.base.join(format!("{RUN}{name}"));
        private(&folder)?;
        self.folder = Some(folder.clone());
        Ok(folder)
    }

    /// A file that keeps its name, in a folder of its own.
    fn put(&mut self, name: &str, text: &str) -> Done<String> {
        let name = Path::new(name)
            .file_name()
            .ok_or("A file needs a name.")?
            .to_owned();
        self.count += 1;
        let folder = self.folder()?.join(self.count.to_string());
        private(&folder)?;
        let path = folder.join(name);
        let mut options = OpenOptions::new();
        let made = options.write(true).create_new(true).mode(0o600).open(&path);
        let written = made.and_then(|mut file| file.write_all(text.as_bytes()));
        written.map_err(|error| format!("The file for the program could not be made: {error}."))?;
        path.into_os_string()
            .into_string()
            .map_err(|_| "The folder has a name that is not text.".into())
    }
}

fn private(folder: &Path) -> Done<()> {
    let made = DirBuilder::new().mode(0o700).create(folder);
    made.map_err(|error| format!("The folder for the program could not be made: {error}."))
}

/// Get everything that a program needs, or nothing. `base` is in memory only.
pub fn prepare(
    base: &Path,
    plan: &Plan,
    mut get: impl FnMut(&Wanted) -> Done<Secret>,
) -> Done<Ready> {
    let mut wrong = Vec::new();
    let mut secrets = Vec::new();
    let mut take = |wanted: &Wanted| {
        let secret = get(wanted);
        secrets.extend(secret.iter().cloned());
        secret
    };
    let mut shelf = Shelf {
        base: base.to_owned(),
        folder: None,
        count: 0,
    };
    let (mut env, mut texts, mut keys) = (Vec::new(), Vec::new(), Vec::new());
    for (name, source) in &plan.env {
        crate::project::variable(name)?;
        match source {
            Source::Plain(text) => env.push((name.clone(), Secret::new(text.clone()))),
            Source::Secret(wanted) => match take(wanted) {
                Ok(secret) if secret.contains('\0') => wrong.push(format!("{wanted} is no text.")),
                Ok(secret) => env.push((name.clone(), secret)),
                Err(why) => wrong.push(why),
            },
            Source::File(wanted) => match take(wanted) {
                Ok(secret) => texts.push((Some(name.clone()), wanted.item.clone(), secret)),
                Err(why) => wrong.push(why),
            },
        }
    }
    for (name, text) in &plan.files {
        match fill(name, text, &mut take) {
            Ok((text, _)) => texts.push((None, name.clone(), text)),
            Err(why) => wrong.push(why),
        }
    }
    for wanted in &plan.ssh {
        // Without a field this is the private part.
        match take(wanted).and_then(|private| ssh::read(&private)) {
            Ok(key) => keys.push(key),
            Err(why) => wrong.push(format!("{wanted}: {why}")),
        }
    }
    if !wrong.is_empty() {
        wrong.dedup();
        return Err(wrong.join("\n"));
    }
    let running = Arc::new(Running {
        folder: Mutex::new(None),
        keys: Arc::new(Mutex::new(keys)),
        ended: Arc::new(AtomicBool::new(false)),
    });
    let mut files = Vec::new();
    let made = (|| {
        for (variable, name, text) in &texts {
            let path = shelf.put(name, text)?;
            match variable {
                Some(variable) => env.push((variable.clone(), Secret::new(path))),
                None => files.push((name.clone(), path)),
            }
        }
        if !plan.ssh.is_empty() {
            let socket = shelf.folder()?.join("ssh");
            let listener = UnixListener::bind(&socket)
                .and_then(|listener| listener.set_nonblocking(true).map(|()| listener))
                .map_err(|error| format!("Nothing can be signed now: {error}."))?;
            let (keys, ended) = (running.keys.clone(), running.ended.clone());
            std::thread::spawn(move || sign(&listener, &keys, &ended));
            let socket = socket.into_os_string().into_string();
            let socket = socket.map_err(|_| "The folder has a name that is not text.")?;
            env.push(("SSH_AUTH_SOCK".into(), Secret::new(socket)));
        }
        Ok(())
    })();
    // From here on it is taken away again, also if something went wrong.
    *running.folder.lock().map_err(|_| "Vault stopped.")? = shelf.folder.take();
    made.map(|()| Ready {
        env,
        files,
        secrets,
        running,
    })
}

fn sign(listener: &UnixListener, keys: &Keys, ended: &Arc<AtomicBool>) {
    while !ended.load(Ordering::SeqCst) {
        let Ok((stream, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        let peer = rustix::net::sockopt::socket_peercred(&stream);
        if peer.is_ok_and(|peer| peer.uid == rustix::process::getuid()) {
            let keys = keys.clone();
            std::thread::spawn(move || conversation(stream, &keys));
        }
    }
}

fn conversation(mut stream: UnixStream, keys: &Keys) -> Option<()> {
    stream.set_nonblocking(false).ok()?;
    loop {
        let mut length = [0; 4];
        stream.read_exact(&mut length).ok()?;
        let length = u32::from_be_bytes(length) as usize;
        if length > ssh::MAX_MESSAGE {
            return None;
        }
        let mut message = vec![0; length];
        stream.read_exact(&mut message).ok()?;
        // Empty once the program ended or somebody locked the vault.
        let answer = ssh::answer(&keys.lock().ok()?, &message);
        let length = u32::try_from(answer.len()).ok()?.to_be_bytes();
        stream.write_all(&length).ok()?;
        stream.write_all(&answer).ok()?;
    }
}

/// The program with its files in the place of those that only name secrets.
pub fn words(program: &[String], files: &[(String, String)]) -> Vec<String> {
    let place = |word: &String| {
        let file = files.iter().find(|(name, _)| name == word);
        file.map_or(word, |(_, path)| path).clone()
    };
    program.iter().map(place).collect()
}

/// Everything that a program could print to say what a secret is, in the ways
/// that happen by accident. Whoever allows an action has to know that a program
/// can also change a secret in other ways.
fn forms(secret: &str) -> Vec<String> {
    let bytes = secret.as_bytes();
    let mut forms = vec![secret.to_owned()];
    forms.extend(secret.lines().map(str::to_owned));
    let quoted = serde_json::to_string(secret).unwrap_or_default();
    forms.push(quoted.trim_matches('"').to_owned());
    forms.push(bytes.iter().map(|b| format!("{b:02x}")).collect());
    forms.push(bytes.iter().map(|b| format!("{b:02X}")).collect());
    let web = |b: &u8| match b.is_ascii_alphanumeric() || b"-_.~".contains(b) {
        true => char::from(*b).to_string(),
        false => format!("%{b:02X}"),
    };
    forms.push(bytes.iter().map(web).collect());
    // Base64 depends on what stands before the secret, so the ends are cut off.
    const SIGNS: [&[u8; 2]; 2] = [b"+/", b"-_"];
    for signs in SIGNS {
        for before in 0..3 {
            let padded: Vec<u8> = std::iter::repeat_n(0, before)
                .chain(bytes.iter().copied())
                .collect();
            let whole = base64(&padded, signs);
            let start = [0, 2, 3][before];
            let end = padded.len() / 3 * 4;
            forms.push(whole.get(start..end).unwrap_or_default().to_owned());
        }
    }
    // Shorter ones would hide half of any text.
    forms.retain(|form| form.len() >= 4);
    forms.sort_by_key(|form| std::cmp::Reverse(form.len()));
    forms.dedup();
    forms
}

fn base64(bytes: &[u8], signs: &[u8; 2]) -> String {
    let sign = |six: u32| {
        let six = (six & 63) as u8;
        char::from(match six {
            0..=25 => b'A' + six,
            26..=51 => b'a' + six - 26,
            52..=61 => b'0' + six - 52,
            62 => signs[0],
            _ => signs[1],
        })
    };
    let mut out = String::new();
    for three in bytes.chunks(3) {
        let at = |i: usize| u32::from(three.get(i).copied().unwrap_or(0));
        let all = at(0) << 16 | at(1) << 8 | at(2);
        out.extend((0..=three.len()).map(|i| sign(all >> (18 - 6 * i))));
    }
    out
}

pub fn hide(text: &str, secrets: &[Secret]) -> String {
    let mut forms: Vec<String> = secrets.iter().flat_map(|secret| forms(secret)).collect();
    forms.sort_by_key(|form| std::cmp::Reverse(form.len()));
    forms.iter().fold(text.to_owned(), |text, form| {
        text.replace(form.as_str(), "[hidden]")
    })
}

/// Do what an assistant asked for. It gets what the program printed, without the
/// secrets, and how it ended.
pub fn perform(action: &Action, ready: &Ready) -> Done<(String, Option<i32>)> {
    let words = words(&action.program, &ready.files);
    let (program, rest) = words.split_first().ok_or("The action has no program.")?;
    let mut command = Command::new(program);
    command
        .args(rest)
        .current_dir(&action.folder)
        .envs(ready.env.iter().map(|(name, value)| (name, &**value)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    let mut child = command
        .spawn()
        .map_err(|error| format!("{program} did not start: {error}."))?;
    let out = Arc::new(Mutex::new(Vec::new()));
    let pipes: [Option<Box<dyn Read + Send>>; 2] = [
        child.stdout.take().map(|pipe| Box::new(pipe) as _),
        child.stderr.take().map(|pipe| Box::new(pipe) as _),
    ];
    let readers: Vec<_> = pipes
        .into_iter()
        .flatten()
        .map(|mut pipe| {
            let out = out.clone();
            std::thread::spawn(move || {
                let mut part = [0; 4096];
                while let Ok(length @ 1..) = pipe.read(&mut part) {
                    let Ok(mut out) = out.lock() else { return };
                    // Read on, so that the program does not get stuck.
                    let room = (MAX_OUTPUT * 2).saturating_sub(out.len());
                    out.extend_from_slice(&part[..length.min(room)]);
                }
            })
        })
        .collect();
    let end = Instant::now() + MAX_TIME;
    let ended = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < end && !ready.running.ended() => {
                std::thread::sleep(Duration::from_millis(30));
            }
            _ => break None,
        }
    };
    if let Some(group) = Pid::from_raw(child.id().cast_signed()) {
        // Whatever it left behind would hold on to the secrets.
        let _ = kill_process_group(group, Signal::KILL);
    }
    let _ = child.wait();
    // Something that left the group can still hold the other end. Nobody waits
    // for it, and what it prints from now on is lost.
    let end = Instant::now() + Duration::from_secs(2);
    while Instant::now() < end && !readers.iter().all(|reader| reader.is_finished()) {
        std::thread::sleep(Duration::from_millis(10));
    }
    let out = std::mem::take(&mut *out.lock().map_err(|_| "Vault stopped.")?);
    let mut text = hide(&String::from_utf8_lossy(&out), &ready.secrets);
    if text.len() > MAX_OUTPUT {
        let end = (0..=MAX_OUTPUT).rev().find(|&at| text.is_char_boundary(at));
        text.truncate(end.unwrap_or(0));
        text.push_str("\n[more was printed]");
    }
    match ended {
        Some(status) => Ok((text, status.code())),
        None => Err(format!(
            "The action was stopped: it took too long, or the vault was locked. Until then it printed:\n{text}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secret(text: &str) -> Secret {
        Secret::new(text.to_owned())
    }

    #[test]
    fn a_secret_is_hidden_in_every_usual_form() {
        let word = "a+B/c\"d e\u{e9}fgh";
        let all = [secret(word)];
        let hex: String = word.bytes().map(|b| format!("{b:02x}")).collect();
        let mut texts = vec![
            format!("x{word}x"),
            serde_json::to_string(word).unwrap(),
            hex.clone(),
            hex.to_uppercase(),
            "a%2BB%2Fc%22d%20e%C3%A9fgh".into(),
        ];
        for signs in [b"+/", b"-_"] {
            for before in ["", "u", "us", "use", "user:"] {
                texts.push(base64(format!("{before}{word}after").as_bytes(), signs));
            }
        }
        for text in texts {
            let hidden = hide(&text, &all);
            assert!(hidden.contains("[hidden]"), "{text} became {hidden}");
            assert!(!hidden.contains("B/c") && !hidden.contains(&hex[4..12]));
        }
        assert_eq!(hide("nothing here", &all), "nothing here");
        assert_eq!(
            hide("one\nsecond line\n", &[secret("first line\nsecond line")]),
            "one\n[hidden]\n"
        );
        // Too short to be hidden without hiding everything.
        assert_eq!(hide("1 of 10", &[secret("1")]), "1 of 10");
        assert_eq!(base64(b"any carnal pleas", b"+/"), "YW55IGNhcm5hbCBwbGVhcw");
    }

    #[test]
    fn all_that_is_missing_is_said_at_once() {
        let base = std::env::temp_dir();
        let env = crate::project::read("A = one\nB = two\nC = three").unwrap();
        let plan = Plan {
            env,
            ..Plan::default()
        };
        let got = prepare(&base, &plan, |wanted| match &*wanted.item {
            "two" => Ok(secret("made-up")),
            other => Err(format!("There is nothing called {other}.")),
        });
        let why = got.err().unwrap();
        assert_eq!(
            why,
            "There is nothing called one.\nThere is nothing called three."
        );
    }

    #[test]
    fn an_action_leaves_nothing_behind_and_waits_for_nobody() {
        let ready = prepare(&std::env::temp_dir(), &Plan::default(), |_| {
            Ok(secret("made-up"))
        });
        let ready = ready.ok().unwrap();
        let run = |text: &str| {
            let action = Action {
                about: String::new(),
                program: ["sh", "-c", text].map(str::to_owned).into(),
                folder: std::env::temp_dir(),
                plan: Plan::default(),
            };
            let start = Instant::now();
            let (said, code) = perform(&action, &ready).unwrap();
            assert_eq!(code, Some(0));
            assert!(start.elapsed() < Duration::from_secs(20), "it waited");
            said.trim().parse::<u32>().unwrap()
        };
        let gone = |process: u32| {
            let state = std::fs::read_to_string(format!("/proc/{process}/stat"));
            state.is_err() || state.is_ok_and(|text| text.contains(") Z "))
        };
        let left = run("sleep 60 & echo $!");
        std::thread::sleep(Duration::from_millis(200));
        assert!(gone(left), "it went on by itself");
        // This one gets out of the group. It cannot make anybody wait.
        let out = run("setsid sleep 60 & sleep 1; echo $!");
        assert!(!gone(out));
        let out = Pid::from_raw(out.cast_signed()).unwrap();
        rustix::process::kill_process(out, Signal::KILL).unwrap();
    }

    #[test]
    fn files_are_private_and_go_away() {
        use std::os::unix::fs::PermissionsExt;
        let env = crate::project::read("KEY = @shop").unwrap();
        let files = vec![("dir/c.yaml".into(), "a: vault://me/shop".into())];
        let plan = Plan {
            env,
            files,
            ..Plan::default()
        };
        let ready = prepare(&std::env::temp_dir(), &plan, |_| Ok(secret("made-up")));
        let ready = ready.ok().unwrap();
        let (key, filled) = (&*ready.env[0].1, &ready.files[0].1);
        assert_eq!(std::fs::read_to_string(&**key).unwrap(), "made-up");
        assert_eq!(std::fs::read_to_string(filled).unwrap(), "a: \"made-up\"");
        assert!(filled.ends_with("/c.yaml"));
        let folder = Path::new(filled).ancestors().nth(2).unwrap();
        for (path, mode) in [(Path::new(filled), 0o600), (folder, 0o700)] {
            assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, mode);
        }
        assert_eq!(
            words(&["x".into(), "dir/c.yaml".into()], &ready.files),
            ["x", filled]
        );
        let folder = folder.to_owned();
        ready.running.end();
        assert!(!folder.exists());
    }
}
