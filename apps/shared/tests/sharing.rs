// SPDX-License-Identifier: GPL-3.0-only
//! Giving a Wi-Fi to somebody who is there. Made-up data only.

use goreecloud_vault_app::folder::Folder;
use goreecloud_vault_app::vault::{
    Ask, Capture, Code, Device, Effect, Give, Page, SHARED_FOR, Secret, Setting, Vault,
};
use goreecloud_vault_records::kinds::Kind;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

const PHRASE: &str = "made-up words for a test";
const NOON: u64 = 1_798_027_200;
const NAME: &str = "Example; home";
const PASSWORD: &str = "maple7:river3,cloud8";

struct Computer {
    path: PathBuf,
    time: Arc<AtomicU64>,
    vault: Option<Vault>,
}

impl Drop for Computer {
    fn drop(&mut self) {
        self.vault = None;
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn secret(text: &str) -> Secret {
    Secret::new(text.to_owned())
}

impl Computer {
    fn with(parts: &[(&str, &str)]) -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("vault-sharing-test-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let time = Arc::new(AtomicU64::new(NOON));
        let clock = {
            let time = time.clone();
            Arc::new(move || time.load(Ordering::Relaxed))
        };
        let vault = Vault::new(Folder::open(&path).unwrap(), clock, Device::Computer);
        let mut it = Self {
            path,
            time,
            vault: Some(vault),
        };
        it.ask(Ask::Choose(secret(PHRASE)));
        let vault = it.vault.as_ref().unwrap();
        let groups: Vec<_> = vault.view().groups.iter().map(|g| g.to_string()).collect();
        it.ask(Ask::WroteItDown);
        it.ask(Ask::Confirm(secret(&groups.join("-"))));
        it.ask(Ask::Unlock(secret(PHRASE), false));
        it.ask(Ask::New(Kind::Wifi));
        let parts = parts
            .iter()
            .map(|(label, text)| ((*label).into(), secret(text)));
        it.ask(Ask::SaveItem("Home network".into(), parts.collect()));
        it
    }

    fn ask(&mut self, ask: Ask) -> Effect {
        self.vault.as_mut().unwrap().handle(ask)
    }

    fn view(&self) -> &goreecloud_vault_app::vault::View {
        self.vault.as_ref().unwrap().view()
    }

    fn wait(&mut self, seconds: u64) {
        self.time.fetch_add(seconds, Ordering::Relaxed);
        self.ask(Ask::Tick);
    }
}

/// What a camera reads: eight points for each square, and an empty edge of four.
fn read(code: &Code) -> String {
    let side = (code.side + 8) * 8;
    let mut picture = rqrr::PreparedImage::prepare_from_greyscale(side, side, |x, y| {
        let at = |v: usize| (v / 8).checked_sub(4).filter(|v| *v < code.side);
        match (at(x), at(y)) {
            (Some(x), Some(y)) if code.squares[y * code.side + x] == 1 => 0,
            _ => 255,
        }
    });
    let grids = picture.detect_grids();
    assert_eq!(grids.len(), 1);
    grids[0].decode().unwrap().1
}

fn copied(effect: Effect) -> String {
    match effect {
        Effect::Copy(text, seconds) => {
            assert_eq!(seconds, 30);
            text.to_string()
        }
        _ => String::new(),
    }
}

#[test]
fn a_camera_reads_the_name_and_the_password() {
    let parts = [
        ("network", NAME),
        ("password", PASSWORD),
        ("protection", "WPA2 or WPA3"),
    ];
    let mut computer = Computer::with(&parts);
    computer.ask(Ask::Share);
    let view = computer.view();
    assert_eq!(view.page, Page::Share);
    let shared = view.shared.as_ref().unwrap();
    assert_eq!(shared.network, NAME);
    assert_eq!(shared.password.as_ref().unwrap().as_str(), PASSWORD);
    let wanted = r"WIFI:T:WPA;S:Example\; home;P:maple7\:river3\,cloud8;;";
    assert_eq!(read(shared.code.as_ref().unwrap()), wanted);

    let both = format!("Wi-Fi: {NAME}\nPassword: {PASSWORD}");
    assert_eq!(copied(computer.ask(Ask::CopyShared(Give::Network))), NAME);
    assert_eq!(
        copied(computer.ask(Ask::CopyShared(Give::Password))),
        PASSWORD
    );
    assert_eq!(copied(computer.ask(Ask::CopyShared(Give::Both))), both);
    assert_eq!(computer.view().page, Page::Share, "copying does not end it");
}

#[test]
fn letters_of_any_language_arrive() {
    let mut computer = Computer::with(&[("network", "Café 家"), ("password", "schön warm hier")]);
    computer.ask(Ask::Share);
    let shared = computer.view().shared.as_ref().unwrap();
    assert_eq!(
        read(shared.code.as_ref().unwrap()),
        "WIFI:T:WPA;S:Café 家;P:schön warm hier;;"
    );
}

#[test]
fn an_open_network_gives_no_password() {
    let parts = [
        ("network", "Guests"),
        ("password", PASSWORD),
        ("protection", "None"),
    ];
    let mut computer = Computer::with(&parts);
    computer.ask(Ask::Share);
    let shared = computer.view().shared.as_ref().unwrap();
    assert!(shared.password.is_none());
    assert_eq!(shared.message.as_str(), "Wi-Fi: Guests");
    assert_eq!(
        read(shared.code.as_ref().unwrap()),
        "WIFI:T:nopass;S:Guests;;"
    );
    assert_eq!(copied(computer.ask(Ask::CopyShared(Give::Password))), "");
}

#[test]
fn the_page_closes_by_itself() {
    let mut computer = Computer::with(&[("network", NAME), ("password", PASSWORD)]);
    computer.ask(Ask::Setting(Setting::Screenshots(Capture::Always)));
    computer.ask(Ask::Setting(Setting::SecretScreenshots(Capture::Block)));
    let covered = |computer: &Computer| computer.view().covered_when_left();
    assert!(!covered(&computer));
    computer.ask(Ask::Share);
    assert!(covered(&computer), "it shows a password");
    computer.wait(SHARED_FOR - 1);
    assert!(computer.view().shared.is_some());
    computer.ask(Ask::Touch);
    computer.wait(1);
    assert!(computer.view().shared.is_none());
    assert_eq!(computer.view().page, Page::Passwords);
    assert!(!covered(&computer));
    assert_eq!(
        computer.view().note.text,
        "The page for sharing closed by itself."
    );
    assert_eq!(copied(computer.ask(Ask::CopyShared(Give::Both))), "");
}

#[test]
fn nothing_of_it_stays() {
    let ways: [fn() -> Ask; 4] = [
        || Ask::Go(Page::Settings),
        || Ask::Go(Page::Passwords),
        || Ask::Edit(true),
        || Ask::Lock,
    ];
    for way in ways {
        let mut computer = Computer::with(&[("network", NAME), ("password", PASSWORD)]);
        computer.ask(Ask::Share);
        assert!(computer.view().shared.is_some());
        computer.ask(way());
        assert!(computer.view().shared.is_none());
    }
}

#[test]
fn only_a_network_with_a_name_can_be_shared() {
    let mut computer = Computer::with(&[("password", PASSWORD)]);
    computer.ask(Ask::Share);
    assert!(computer.view().shared.is_none());
    assert_eq!(
        computer.view().note.text,
        "Write down the name of the network first."
    );
    computer.ask(Ask::New(Kind::Password));
    let login = ["Router", "me", "router.example", ""].map(String::from);
    computer.ask(Ask::Save(login));
    computer.ask(Ask::Share);
    assert!(computer.view().shared.is_none(), "a login is no Wi-Fi");
    // Nobody can open the page without going through it.
    computer.ask(Ask::Go(Page::Share));
    assert_eq!(computer.view().page, Page::Passwords);
}
