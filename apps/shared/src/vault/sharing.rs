// SPDX-License-Identifier: GPL-3.0-only
//! Giving a Wi-Fi to somebody who is there: a code for their camera, and the name
//! and the password in words.

use super::words::{bad, plain};
use super::{Effect, Page, Secret, Vault};
use goreecloud_vault_records::kinds::{Kind, wifi_code};
use qrcodegen_no_heap::{QrCode, QrCodeEcc, Version};
use zeroize::Zeroizing;

/// The page closes by itself after so many seconds.
pub const SHARED_FOR: u64 = 120;

/// The squares of a code for a camera. They say what the text says, so they are
/// as secret as it is.
#[derive(Clone, Eq, PartialEq)]
pub struct Code {
    /// How many squares there are on each side.
    pub side: usize,
    /// Row by row, 1 for a dark one.
    pub squares: Zeroizing<Vec<u8>>,
}

impl Code {
    /// `None` for more than a code can hold.
    fn new(text: &str) -> Option<Self> {
        // The library has no memory of its own, so all that it used is cleared.
        let size = Version::MAX.buffer_len();
        let mut work = Zeroizing::new(vec![0; size]);
        let mut out = Zeroizing::new(vec![0; size]);
        let (first, last) = (Version::MIN, Version::MAX);
        let level = QrCodeEcc::Medium;
        let code =
            QrCode::encode_text(text, &mut work, &mut out, level, first, last, None, true).ok()?;
        let side = code.size();
        let count = usize::try_from(side).ok()?;
        let mut squares = Zeroizing::new(Vec::with_capacity(count * count));
        squares.extend(
            (0..side)
                .flat_map(|y| (0..side).map(move |x| (x, y)))
                .map(|(x, y)| u8::from(code.get_module(x, y))),
        );
        Some(Self {
            side: count,
            squares,
        })
    }
}

/// What the page shows. No `Debug`, because of the password.
#[derive(Clone, Eq, PartialEq)]
pub struct Shared {
    pub network: String,
    /// `None` when anybody can join.
    pub password: Option<Secret>,
    pub code: Option<Code>,
    /// Both, as somebody would write them down for somebody else.
    pub message: Secret,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Give {
    Network,
    Password,
    Both,
}

impl Vault {
    /// Only the Wi-Fi that is picked.
    pub(super) fn share(&mut self) {
        let item = self.picked_item().and_then(|item| self.record(item));
        let Some((Kind::Wifi, record)) = item else {
            return;
        };
        let field = |label: &str| {
            let mut fields = record.fields().iter();
            let field = fields.find(|field| field.label == label);
            field.map_or("", |field| &**field.text)
        };
        let (network, password) = (field("network"), field("password"));
        let code = wifi_code(
            network,
            password,
            field("protection"),
            field("hidden") == "Yes",
        );
        let Some(text) = code else {
            self.view.note = bad("Write down the name of the network first.");
            return;
        };
        // An open network can have an old password beside it. It opens nothing.
        let open = text.starts_with("WIFI:T:nopass;");
        let password = (!open).then_some(password);
        // Never grows, so that no part of the password is left behind.
        let size = 24 + network.len() + password.map_or(0, str::len);
        let mut message = Zeroizing::new(String::with_capacity(size));
        message.push_str("Wi-Fi: ");
        message.push_str(network);
        if let Some(password) = password {
            message.push_str("\nPassword: ");
            message.push_str(password);
        }
        let shared = Shared {
            network: network.to_owned(),
            password: password.map(|text| Secret::new(text.to_owned())),
            code: Code::new(&text),
            message,
        };
        self.leave_page();
        self.view.page = Page::Share;
        self.view.shared = Some(shared);
        self.shared_at = (self.clock)();
    }

    /// Nobody has to remember to close it. A clock that was set back closes it too.
    pub(super) fn end_sharing(&mut self, now: u64) {
        let since = now.checked_sub(self.shared_at);
        if self.view.shared.is_some() && since.is_none_or(|since| since >= SHARED_FOR) {
            self.leave_page();
            self.view.note = plain("The page for sharing closed by itself.");
        }
    }

    pub(super) fn copy_shared(&mut self, what: Give) -> Effect {
        let Some(shared) = &self.view.shared else {
            return Effect::None;
        };
        let (name, text) = match what {
            Give::Network => ("Name", Some(Secret::new(shared.network.clone()))),
            Give::Password => ("Password", shared.password.clone()),
            Give::Both => ("Name and password", Some(shared.message.clone())),
        };
        match text {
            Some(text) => self.copy(name, text),
            None => Effect::None,
        }
    }
}
