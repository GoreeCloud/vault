// SPDX-License-Identifier: GPL-3.0-only
//! Makes a vault with something of everything in it, for `tests/files`, and says
//! what is in there. Later versions of Vault have to open it, so this is run once
//! for each version of the format, and never again: `cargo run --example
//! files_of_today <new folder>`. Everything in it is made up.

use goreecloud_vault_app::folder::Folder;
use goreecloud_vault_app::vault::{
    Ask, Device, Home, NewPasskey, PasskeyAsk, Place, Secret, This, Vault,
};
use goreecloud_vault_records::kinds::Kind;
use goreecloud_vault_records::passkeys::Keeper;
use std::path::PathBuf;
use std::sync::Arc;

#[path = "../tests/told/mod.rs"]
mod told;

fn secret(text: &str) -> Secret {
    Secret::new(text.into())
}

fn login(vault: &mut Vault, parts: [&str; 4]) -> u32 {
    vault.handle(Ask::Edit(false));
    vault.handle(Ask::Save(parts.map(Into::into)));
    vault.view().picked.as_ref().expect("it was just saved").0
}

fn item(vault: &mut Vault, kind: Kind, name: &str, parts: &[(&str, &str)]) -> u32 {
    vault.handle(Ask::New(kind));
    let parts = parts
        .iter()
        .map(|(label, text)| ((*label).into(), secret(text)));
    vault.handle(Ask::SaveItem(name.into(), parts.collect()));
    assert_eq!(vault.view().note.text, "Saved.");
    vault.view().picked.as_ref().expect("it was just saved").0
}

fn main() {
    let path = std::env::args_os().nth(1).map(PathBuf::from);
    let folder = Folder::open(&path.expect("Say where the new folder goes.")).expect("a folder");
    let mut vault = Vault::new(folder, Arc::new(|| told::NOON), Device::Phone);
    vault.handle(Ask::Choose(secret(told::PHRASE)));
    let groups: Vec<_> = vault.view().groups.iter().map(|g| g.to_string()).collect();
    vault.handle(Ask::WroteItDown);
    vault.handle(Ask::Confirm(secret(&groups.join("-"))));
    vault.handle(Ask::Unlock(secret(told::PHRASE), false));
    assert_eq!(vault.view().place, Place::Open);

    let router = login(
        &mut vault,
        ["Home router", "admin", "router.example", "Größe\n日本"],
    );
    let identity = login(&mut vault, ["Identity", "ada", "id.example.org", ""]);
    item(
        &mut vault,
        Kind::Note,
        "Présent ideas",
        &[("text", "one\n\ttwo")],
    );
    let card = [("number", "4111111111111111"), ("expires", "2028-01")];
    let card = item(&mut vault, Kind::Card, "Family card", &card);
    item(&mut vault, Kind::Wifi, "Guests", &[("network", "guests")]);
    let hidden = login(&mut vault, ["Diary", "ada", "diary.example", ""]);

    vault.handle(Ask::NewFolder("Home".into()));
    let folder = vault.view().folders[0].0;
    vault.handle(Ask::Pick(router));
    vault.handle(Ask::PutInto(folder, true));
    vault.handle(Ask::Pick(card));
    vault.handle(Ask::Favorite(true));
    vault.handle(Ask::Pick(hidden));
    vault.handle(Ask::Hide(true));

    for (id, keeper, device) in [(1, Keeper::Device, "Phone"), (2, Keeper::Vault, "")] {
        let (name, keys) = (device.into(), Default::default());
        vault.is_on(This { name, keys });
        let new = NewPasskey {
            keeper,
            id: vec![id; 32],
            address: "id.example.org".into(),
            account: "ada".into(),
            user: vec![7; 16],
        };
        assert!(vault.keep_passkey(&new, Home::Into(identity)).is_some());
    }
    vault.is_on(This::default());
    vault.handle(Ask::Pick(identity));
    let aside = vault.view().picked.as_ref().expect("it is there");
    let aside = aside.1.passkeys.iter().find(|key| key.name == "Phone");
    let aside = PasskeyAsk::Aside(aside.expect("it was just made").id, true);
    vault.handle(Ask::Passkey(aside));
    vault.handle(Ask::BackUp);
    print!("{}", told::everything(&mut vault));
}
