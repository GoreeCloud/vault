// SPDX-License-Identifier: GPL-3.0-only
//! Exercise the Android writer without a phone, credentials or a database.
//! Run only inside a fresh private test directory.
#[path = "../shared/src/bundle.rs"]
mod bundle;

use bundle::Part;
use std::fs::{self, File};
use std::io::{self, Write};

fn main() -> io::Result<()> {
    for count in 1..=2 {
        let mut parts = Vec::new();
        for (part, name, size) in [(Part::Vault, "vault", 257), (Part::Codes, "codes", 513)]
            .into_iter()
            .take(count)
        {
            let name = format!("{count}-{name}");
            File::create_new(&name)?.write_all(&vec![42; size])?;
            parts.push((part, File::open(name)?));
        }
        let path = format!("sample-{count}");
        bundle::make(parts, &mut File::create_new(&path)?)?;
        bundle::open(File::open(path)?, |part| {
            File::create_new(format!("restored-{count}-{part:?}"))
        })?;
        assert_eq!(fs::read(format!("restored-{count}-Vault"))?, vec![42; 257]);
        if count == 2 {
            assert_eq!(fs::read("restored-2-Codes")?, vec![42; 513]);
        }
    }
    Ok(())
}
