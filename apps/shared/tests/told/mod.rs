// SPDX-License-Identifier: GPL-3.0-only
//! Everything that a person can find in a vault, as text.

use goreecloud_vault_app::vault::{Ask, Secret, Vault};
use std::fmt::Write;

/// Made up, and written down here for everyone.
pub const PHRASE: &str = "made-up words for old files";
/// Noon in UTC on December 23, 2026.
pub const NOON: u64 = 1_798_027_200;

pub fn everything(vault: &mut Vault) -> String {
    let mut out = String::new();
    vault.handle(Ask::Reveal(Secret::new(PHRASE.into())));
    let view = vault.view();
    let folders = view.folders.clone();
    let hidden = view.hidden.clone().expect("the passphrase is right");
    let mut rows = view.rows.clone();
    rows.extend(hidden);
    for row in rows {
        vault.handle(Ask::Pick(row.id));
        vault.handle(Ask::ShowPassword(true));
        let picked = vault.view().picked.as_ref().expect("it is on the list");
        let picked = picked.1.clone();
        let kind = row.kind.map_or("?", |kind| kind.facts().word);
        writeln!(out, "{} ({kind})", row.name).unwrap();
        let mut line = |name: &str, text: &str| writeln!(out, "  {name}: {text:?}").unwrap();
        line("changed", &row.changed_at.to_string());
        line("says", &row.user);
        if picked.readable {
            line("website", &picked.site);
            line("note", &picked.note);
            let password = vault.view().password.as_ref();
            line("password", password.map_or("", |text| text));
        }
        for folder in folders.iter().filter(|(id, _)| row.folders.contains(id)) {
            line("folder", &folder.1);
        }
        if row.favorite {
            line("favorite", "yes");
        }
        if picked.hidden {
            line("hidden", "yes");
        }
        for part in &picked.parts {
            vault.handle(Ask::ShowPart(Some(part.label.clone())));
            let shown = vault.view().part.as_ref();
            line(&part.label, shown.map_or("", |(_, text)| text));
        }
        let mut keys = picked.passkeys;
        keys.sort_by(|a, b| a.name.cmp(&b.name));
        for key in keys {
            let facts = [&key.name, &key.device, &key.kept, &key.state, &key.website];
            let more = [&key.account, &key.made, &key.used];
            let all: Vec<_> = facts.into_iter().chain(more).map(|t| &**t).collect();
            line("passkey", &all.join(" | "));
        }
    }
    out
}
