// SPDX-License-Identifier: GPL-3.0-only
//! The program that keeps the vaults open, and its socket.
//!
//! It runs only while a vault is open. Its memory cannot be read by other
//! programs of the same user, and nothing of it is ever written to a disk.

use crate::Done;
use crate::action::{RUN, Running, perform};
use crate::keeper::{Keeper, Who};
use crate::terminal::{Terminal, plain};
use crate::users::Users;
use crate::wire::{Link, Reply, Request, receive, send};
use goreecloud_vault_app::vault::Clock;
use rustix::process::{DumpableBehavior, getuid, set_dumpable_behavior, setsid};
use std::fs::{DirBuilder, File, OpenOptions, Permissions};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub fn clock() -> Clock {
    Arc::new(|| {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        now.map_or(0, |time| time.as_secs())
    })
}

/// A folder that exists only in memory, and only for this user.
pub fn runtime() -> Done<PathBuf> {
    let base = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    let base = base.filter(|path| path.is_absolute()).ok_or(
        "This session has no private folder in memory (XDG_RUNTIME_DIR). Log in directly, and not with su or sudo.",
    )?;
    let folder = base.join("gc-vault");
    let made = DirBuilder::new().mode(0o700).create(&folder);
    if let Err(error) = made
        && error.kind() != std::io::ErrorKind::AlreadyExists
    {
        return Err(format!("{} could not be made: {error}.", folder.display()));
    }
    let facts = folder.symlink_metadata();
    let private = facts.is_ok_and(|facts| {
        facts.is_dir() && facts.uid() == getuid().as_raw() && facts.mode() & 0o077 == 0
    });
    match private {
        true => Ok(folder),
        false => Err(format!(
            "{} is not private. Vault does not use it.",
            folder.display()
        )),
    }
}

pub fn socket(runtime: &Path) -> PathBuf {
    runtime.join("socket")
}

/// Connect, and start the keeper first if there is none.
pub fn start(runtime: &Path) -> Done<Link> {
    let socket = socket(runtime);
    if let Some(link) = Link::to(&socket)? {
        return Ok(link);
    }
    let failed = |error| format!("Vault could not start: {error}.");
    let program = std::env::current_exe().map_err(failed)?;
    Command::new(program)
        .arg("keep")
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(failed)?;
    let end = Instant::now() + Duration::from_secs(10);
    while Instant::now() < end {
        if let Some(link) = Link::to(&socket)? {
            return Ok(link);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Err("Vault could not start.".into())
}

struct Shared {
    keeper: Mutex<Keeper>,
    connections: AtomicUsize,
    last: AtomicU64,
}

/// One keeper at a time, held for as long as it runs.
fn only_one(runtime: &Path) -> Option<File> {
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(false).mode(0o600);
    let lock = options.open(runtime.join("lock")).ok()?;
    lock.try_lock().ok()?;
    Some(lock)
}

/// Seconds without an open vault or a connection until the keeper ends.
const REST: Duration = Duration::from_secs(20);

pub fn keep(users: Users) -> Done<()> {
    let stopped = |error: rustix::io::Errno| format!("Vault could not start: {error}.");
    // Nobody else reads this memory, and a crash leaves no copy of it.
    set_dumpable_behavior(DumpableBehavior::NotDumpable).map_err(stopped)?;
    let _ = setsid(); // it does not end with the terminal
    let runtime = runtime()?;
    let Some(_lock) = only_one(&runtime) else {
        return Ok(()); // another one was faster
    };
    // What an earlier one left behind when it was killed.
    let _ = std::fs::remove_file(socket(&runtime));
    for entry in std::fs::read_dir(&runtime).into_iter().flatten().flatten() {
        if entry
            .file_name()
            .as_encoded_bytes()
            .starts_with(RUN.as_bytes())
        {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
    let failed = |error| format!("Vault could not start: {error}.");
    let listener = UnixListener::bind(socket(&runtime)).map_err(failed)?;
    std::fs::set_permissions(socket(&runtime), Permissions::from_mode(0o600)).map_err(failed)?;
    listener.set_nonblocking(true).map_err(failed)?;
    let shared = Arc::new(Shared {
        keeper: Mutex::new(Keeper::new(users, runtime.clone(), clock())),
        connections: AtomicUsize::new(0),
        last: AtomicU64::new(0),
    });
    let (mut looked, mut needed) = (Instant::now(), Instant::now());
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                needed = Instant::now();
                let shared = shared.clone();
                shared.connections.fetch_add(1, Ordering::SeqCst);
                std::thread::spawn(move || {
                    let _ = serve(stream, &shared);
                    shared.connections.fetch_sub(1, Ordering::SeqCst);
                });
            }
            Err(_) => std::thread::sleep(Duration::from_millis(20)),
        }
        if looked.elapsed() < Duration::from_secs(1) {
            continue;
        }
        looked = Instant::now();
        // If a thread broke down in the middle, nobody knows what is open.
        let Ok(mut keeper) = shared.keeper.lock() else {
            break;
        };
        keeper.tick();
        if !keeper.is_empty() || shared.connections.load(Ordering::SeqCst) > 0 {
            needed = Instant::now();
        }
        if needed.elapsed() > REST {
            break;
        }
    }
    let _ = std::fs::remove_file(socket(&runtime));
    Ok(())
}

fn serve(mut stream: UnixStream, shared: &Shared) -> Option<()> {
    stream.set_nonblocking(false).ok()?;
    let peer = rustix::net::sockopt::socket_peercred(&stream).ok()?;
    if peer.uid != getuid() {
        return None;
    }
    let process = u32::try_from(peer.pid.as_raw_nonzero().get()).ok()?;
    let connection = shared.last.fetch_add(1, Ordering::SeqCst);
    let mut who = Who::Person(Terminal::of(process));
    let mut first = true;
    while let Some(request) = receive::<Request>(&mut stream).ok()? {
        let reply = match request {
            // Rights can be given up here, but never won back.
            Request::Hello { assistant } if first => {
                let name = plain(&assistant).chars().take(60).collect();
                who = Who::Assistant { name, connection };
                Reply::Done {
                    text: String::new(),
                }
            }
            Request::Run { user, plan } => {
                let ready = shared.keeper.lock().ok()?.run(&who, &user, &plan);
                match ready {
                    Ok(ready) => {
                        let (env, files) = (ready.env, ready.files);
                        send(&mut stream, &Reply::Ready { env, files }).ok()?;
                        return until_it_ends(stream, &ready.running);
                    }
                    Err(why) => Reply::No { why },
                }
            }
            Request::Perform { user, name } => {
                let started = shared.keeper.lock().ok()?.start(&who, &user, &name);
                // Nobody else waits for the program.
                let ended = started.and_then(|(action, ready)| {
                    let ended = perform(&action, &ready);
                    ready.running.end();
                    ended
                });
                match ended {
                    Ok((text, code)) => Reply::Output { text, code },
                    Err(why) => Reply::No { why },
                }
            }
            request => shared.keeper.lock().ok()?.handle(&who, request),
        };
        first = false;
        send(&mut stream, &reply).ok()?;
    }
    Some(())
}

/// The program took the place of the one that asked, and has its end of the
/// connection. When it and everything that it started are gone, its files and
/// keys go too. It is not listened to: it is not the person any more.
fn until_it_ends(stream: UnixStream, running: &Running) -> Option<()> {
    use std::io::Read;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let mut stream = stream;
    let mut ignored = [0; 256];
    while !running.ended() {
        match stream.read(&mut ignored) {
            Ok(0) => break,
            Ok(_) => {}
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::Interrupted
                ) => {}
            Err(_) => break,
        }
    }
    running.end();
    Some(())
}
