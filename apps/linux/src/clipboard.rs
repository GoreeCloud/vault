// SPDX-License-Identifier: GPL-3.0-only
//! Copying a password, and taking it away again.

use arboard::{Clipboard, SetExtLinux};
use goreecloud_vault_linux::vault::Secret;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// A thread of its own: on Linux the program that copied something has to hand
/// it out itself for as long as it should be there.
pub struct Copier {
    asks: Option<Sender<(Secret, u64)>>,
    thread: Option<JoinHandle<()>>,
}

impl Copier {
    pub fn start() -> Self {
        let (send, receive) = channel();
        let thread = std::thread::spawn(move || serve(&receive));
        Self {
            asks: Some(send),
            thread: Some(thread),
        }
    }

    pub fn copy(&self, text: Secret, seconds: u64) {
        if let Some(asks) = &self.asks {
            let _ = asks.send((text, seconds)); // it listens until this is dropped
        }
    }
}

/// Take a password away before the program ends. Otherwise it could be handed
/// to a clipboard manager, which would keep it.
impl Drop for Copier {
    fn drop(&mut self) {
        self.asks = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Take it away only if it is still there: what somebody copied since is theirs.
fn clear(clipboard: &mut Clipboard, ours: &Secret) {
    if clipboard.get_text().is_ok_and(|now| now == **ours) {
        let _ = clipboard.clear();
    }
}

fn serve(asked: &Receiver<(Secret, u64)>) {
    let mut clipboard = None;
    let mut held: Option<(Secret, Instant)> = None;
    loop {
        let next = match &held {
            None => asked.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some((_, until)) => asked.recv_timeout(until.saturating_duration_since(Instant::now())),
        };
        match next {
            Ok((text, seconds)) => {
                if clipboard.is_none() {
                    clipboard = Clipboard::new().ok();
                }
                let Some(clipboard) = &mut clipboard else {
                    eprintln!("The clipboard of this desktop cannot be used.");
                    continue;
                };
                // Asks clipboard histories not to keep it. They decide.
                if clipboard
                    .set()
                    .exclude_from_history()
                    .text(text.as_str())
                    .is_ok()
                {
                    held = Some((text, Instant::now() + Duration::from_secs(seconds)));
                }
            }
            Err(why) => {
                if let (Some(clipboard), Some((text, _))) = (&mut clipboard, held.take()) {
                    clear(clipboard, &text);
                }
                if why == RecvTimeoutError::Disconnected {
                    return;
                }
            }
        }
    }
}
