// SPDX-License-Identifier: GPL-3.0-only
//! Showing and changing the sample items of one chamber.
//!
//! Everything is plain text, one line after the other, and every answer is
//! typed. Nothing depends on color, on a place on the screen or on a mouse.

use crate::{Console, End, Live};
use goreecloud_vault_catalog::RecordKind;
use goreecloud_vault_chamber::contents::{Contents, ItemId, Named, Value};
use goreecloud_vault_chamber::live::LiveError;

const NAMES: &str = "vault://trial/";

/// Which device writes. It shows in the names and texts of the samples.
#[derive(Clone, Copy, Eq, PartialEq)]
pub enum Device {
    Laptop,
    Phone,
}

impl Device {
    pub fn name(self) -> &'static str {
        match self {
            Self::Laptop => "laptop",
            Self::Phone => "phone",
        }
    }

    /// Two devices apart must not give one name to different items.
    fn prefix(self) -> &'static str {
        match self {
            Self::Laptop => "item-",
            Self::Phone => "phone-",
        }
    }
}

/// How a person refers to an item: `3`, `phone-1`, or `x1` for one without a
/// name.
fn labelled(contents: &Contents) -> Vec<(String, ItemId)> {
    let mut found: Vec<(usize, usize, ItemId)> = Vec::new();
    for item in contents.items() {
        let mut names = contents.names();
        let name = names.find(|(_, now)| *now == Named::Item(item));
        let name = name.and_then(|(name, _)| name.strip_prefix(NAMES));
        let number = |device: Device| name?.strip_prefix(device.prefix())?.parse().ok();
        found.push(match (number(Device::Laptop), number(Device::Phone)) {
            (Some(number), _) => (0, number, item),
            (None, Some(number)) => (1, number, item),
            (None, None) => (2, found.iter().filter(|f| f.0 == 2).count() + 1, item),
        });
    }
    found.sort();
    let label = |(group, number, item): (usize, usize, ItemId)| {
        let start = ["", Device::Phone.prefix(), "x"][group];
        (format!("{start}{number}"), item)
    };
    found.into_iter().map(label).collect()
}

/// An item's values in the same order on every device.
fn values(contents: &Contents, item: ItemId) -> Vec<&Value> {
    let mut values: Vec<_> = contents.values(item).collect();
    values.sort_by(|a, b| a.payload.cmp(&b.payload));
    values
}

/// Escaped: a file from elsewhere must not control the terminal.
fn plain(value: &Value) -> String {
    String::from_utf8_lossy(&value.payload)
        .escape_debug()
        .to_string()
}

fn text(value: &Value) -> String {
    let note = match value.exposed {
        true => " (a lost device may have this one)",
        false => "",
    };
    format!("{}{note}", plain(value))
}

pub fn show(console: &mut dyn Console, contents: &Contents) {
    let items = labelled(contents);
    if items.is_empty() {
        console.say("There are no items.");
    }
    for (label, item) in &items {
        match values(contents, *item)[..] {
            [value] => console.say(&format!("  {label}  {}", text(value))),
            ref several => {
                let count = several.len();
                console.say(&format!("  {label}  {count} values. Please choose one of:"));
                for value in several {
                    console.say(&format!("       {}", text(value)));
                }
            }
        }
    }
    if items.iter().any(|(label, _)| label.starts_with('x')) {
        console.say(
            "An item marked x has no number. That happens when one device removes an\n\
             item while the other changes it: the change is kept, the number is not.",
        );
    }
    let names = contents.names();
    let retired = names.filter(|(_, now)| *now == Named::Retired).count();
    if retired > 0 {
        console.say(&format!(
            "Numbers no longer in use: {retired}. They are never given to another item."
        ));
    }
}

/// Returns the new item's label.
pub fn add(live: &mut Live, device: Device) -> Result<String, LiveError> {
    live.change(|draft| {
        let start = format!("{NAMES}{}", device.prefix());
        let names = draft.contents().names();
        let number = names.filter(|(name, _)| name.starts_with(&start)).count() + 1;
        let label = match device {
            Device::Laptop => number.to_string(),
            Device::Phone => format!("{}{number}", device.prefix()),
        };
        let text = format!("Made-up item {label}").into_bytes();
        let item = draft.add_record(RecordKind::SecureNote, text.into())?;
        draft.add_reference(&format!("{start}{number}"), item)?;
        Ok(label)
    })
}

/// Show the items and ask for one. `None` if there is no such item.
fn pick(
    console: &mut dyn Console,
    live: &Live,
    prompt: &str,
) -> Result<Option<(String, ItemId)>, End> {
    show(console, live.contents());
    let typed = console.ask(prompt).ok_or(End::Quit)?;
    let mut items = labelled(live.contents()).into_iter();
    let found = items.find(|(label, _)| *label == typed.trim().to_lowercase());
    if found.is_none() {
        console.say("There is no such item. Nothing was changed.");
    }
    Ok(found)
}

pub fn remove(console: &mut dyn Console, live: &mut Live) -> Result<Result<(), LiveError>, End> {
    let Some((label, item)) = pick(console, live, "Number of the item to remove: ")? else {
        return Ok(Ok(()));
    };
    let done = live.change(|draft| draft.retire_record(item));
    Ok(done.map(|()| console.say(&format!("Removed item {label}."))))
}

/// Write a new sample text into an item. `number` tells the texts apart.
pub fn change(
    console: &mut dyn Console,
    live: &mut Live,
    device: Device,
    number: u32,
) -> Result<Result<(), LiveError>, End> {
    let Some((label, item)) = pick(console, live, "Number of the item to change: ")? else {
        return Ok(Ok(()));
    };
    // A new text would end both values, and nobody would have looked at them.
    if live.contents().values(item).count() > 1 {
        console.say("That item has more than one value. Please choose one of them first.");
        return Ok(Ok(()));
    }
    let text = format!("Change {number}, made on the {}", device.name());
    let payload = text.clone().into_bytes();
    let done = live.change(|draft| draft.replace_payload(item, payload.into()));
    Ok(done.map(|()| console.say(&format!("Item {label} is now: {text}"))))
}

/// Go through every item with more than one value and let the person choose.
/// Returns how many were settled.
pub fn settle(console: &mut dyn Console, live: &mut Live) -> Result<Result<usize, LiveError>, End> {
    let open: Vec<_> = labelled(live.contents())
        .into_iter()
        .filter(|(_, item)| live.contents().values(*item).count() > 1)
        .collect();
    if open.is_empty() {
        console.say("Every item has one value. There is nothing to choose.");
    }
    let mut settled = 0;
    for (label, item) in open {
        let found = values(live.contents(), item);
        console.say(&format!("\nItem {label} has {} values:", found.len()));
        for (number, value) in (1..).zip(&found) {
            console.say(&format!("  {number}  {}", text(value)));
        }
        let kept = loop {
            let typed = console
                .ask("Which one should stay? (empty to decide later): ")
                .ok_or(End::Quit)?;
            if typed.trim().is_empty() {
                console.say("Nothing was changed. All values are still there.");
                return Ok(Ok(settled));
            }
            let number = typed.trim().parse::<usize>().ok();
            match number.and_then(|number| found.get(number.checked_sub(1)?)) {
                Some(value) => break *value,
                None => console.say("Please type one of the numbers shown."),
            }
        };
        let (payload, shown) = (kept.payload.clone(), text(kept));
        if let Err(error) = live.change(|draft| draft.replace_payload(item, payload)) {
            return Ok(Err(error));
        }
        console.say(&format!("Item {label} is now: {shown}"));
        settled += 1;
    }
    Ok(Ok(settled))
}

/// Go through the items that a lost device may have. One leaves the list only
/// when the person says that its password was changed where it is used.
pub fn exposed(console: &mut dyn Console, live: &mut Live) -> Result<Result<(), LiveError>, End> {
    loop {
        let contents = live.contents();
        let left: Vec<_> = contents.to_change().collect();
        if left.is_empty() {
            console.say("No password needs to be changed because of a lost device.");
            return Ok(Ok(()));
        }
        let mut items = labelled(contents);
        items.retain(|(_, item)| left.contains(item));
        console.say(&format!(
            "\nA lost device may have {} of your items:",
            items.len()
        ));
        for (label, item) in &items {
            // The line above already says it, unless only one of two is meant.
            match values(contents, *item)[..] {
                [value] => console.say(&format!("  {label}  {}", plain(value))),
                ref several => {
                    for value in several {
                        console.say(&format!("  {label}  {}", text(value)));
                    }
                }
            }
        }
        console.say("Change each password where you use it, then say so here.");
        let typed = console
            .ask("Number of an item whose password you changed (empty to stop): ")
            .ok_or(End::Quit)?;
        let typed = typed.trim().to_lowercase();
        if typed.is_empty() {
            return Ok(Ok(()));
        }
        let Some((label, item)) = items.into_iter().find(|(label, _)| *label == typed) else {
            console.say("That is not on the list. Nothing was changed.");
            continue;
        };
        if contents.values(item).count() > 1 {
            console.say("That item has more than one value. Please choose one of them first.");
            return Ok(Ok(()));
        }
        let new = format!("New made-up password for item {label}").into_bytes();
        if let Err(error) = live.change(|draft| draft.renew(item, new.into())) {
            return Ok(Err(error));
        }
        console.say(&format!("Item {label} is off the list."));
    }
}
