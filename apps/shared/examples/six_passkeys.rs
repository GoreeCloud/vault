// SPDX-License-Identifier: GPL-3.0-only
//! Makes a folder with a vault in which one login has six passkeys, so that the
//! app can be looked at before it makes any itself. Everything in it is made up,
//! and there are no keys: `cargo run --example six_passkeys <new folder>`

use goreecloud_vault_app::folder::Folder;
use goreecloud_vault_app::vault::{
    Ask, Device, Home, NewPasskey, PasskeyAsk, Place, Secret, This, Vault,
};
use goreecloud_vault_records::passkeys::Keeper;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

const PHRASE: &str = "quite different made-up words";

fn secret(text: &str) -> Secret {
    Secret::new(text.into())
}

fn login(vault: &mut Vault, name: &str, user: &str, site: &str) -> u32 {
    vault.handle(Ask::Edit(false));
    vault.handle(Ask::Save([name, user, site, ""].map(Into::into)));
    vault.view().picked.as_ref().expect("it was just saved").0
}

fn keep(vault: &mut Vault, login: u32, address: &str, id: u8, device: Option<&str>) {
    let name = device.unwrap_or("Recovery Passkey").into();
    vault.is_on(This {
        name,
        ..This::default()
    });
    let new = NewPasskey {
        keeper: device.map_or(Keeper::Vault, |_| Keeper::Device),
        id: vec![id; 32],
        address: address.into(),
        account: "ada".into(),
        user: vec![7; 16],
    };
    assert!(vault.keep_passkey(&new, Home::Into(login)).is_some());
}

fn main() {
    let path = std::env::args_os().nth(1).map(PathBuf::from);
    let path = path.expect("Say where the new folder goes.");
    let folder = Folder::open(&path).expect("a new folder");
    let clock = Arc::new(|| {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        now.map_or(0, |time| time.as_secs())
    });
    let mut vault = Vault::new(folder, clock, Device::Phone);
    vault.handle(Ask::Choose(secret(PHRASE)));
    let groups: Vec<_> = vault.view().groups.iter().map(|g| g.to_string()).collect();
    vault.handle(Ask::WroteItDown);
    vault.handle(Ask::Confirm(secret(&groups.join("-"))));
    vault.handle(Ask::Unlock(secret(PHRASE), false));
    assert_eq!(vault.view().place, Place::Open);

    let forum = login(&mut vault, "Forum", "ada", "forum.example");
    keep(
        &mut vault,
        forum,
        "forum.example",
        10,
        Some("Android Phone"),
    );
    let tablet = login(&mut vault, "Forum on the tablet", "ada", "forum.example");
    keep(
        &mut vault,
        tablet,
        "forum.example",
        11,
        Some("Android Tablet"),
    );
    login(
        &mut vault,
        "Garden camera",
        "made-up-owner",
        "camera.example",
    );
    let (name, site) = ("GoreeCloud Identity", "id.example.org");
    let identity = login(&mut vault, name, "ada", site);
    let devices = [
        "Android Phone",
        "Android Tablet",
        "Linux Desktop",
        "Windows Laptop",
    ];
    for (id, device) in (1..).zip(devices) {
        keep(&mut vault, identity, site, id, Some(device));
    }
    keep(&mut vault, identity, site, 5, None);
    vault.handle(Ask::Pick(identity));
    let key = PasskeyAsk::SecurityKey("Hardware Security Key".into());
    vault.handle(Ask::Passkey(key));
    let codes = login(&mut vault, "Recovery codes", "", "");
    vault.handle(Ask::Pick(identity));
    vault.handle(Ask::Passkey(PasskeyAsk::Belongs(codes, true)));
    assert_eq!(
        vault.view().picked.as_ref().map(|(_, p)| p.passkeys.len()),
        Some(6)
    );
}
