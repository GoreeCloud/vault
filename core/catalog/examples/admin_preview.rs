// SPDX-License-Identifier: GPL-3.0-only
//! Offline synthetic preview. No inputs, external data or service calls.
use goreecloud_vault_catalog::admin_inventory::{
    Health, Readiness, ServiceClass, SyntheticEntry, render_preview,
};

fn main() -> std::process::ExitCode {
    if std::env::args_os().len() != 1 {
        eprintln!("This synthetic preview accepts no arguments.");
        return std::process::ExitCode::FAILURE;
    }
    let rows = [
        SyntheticEntry::new(
            1,
            ServiceClass::Identity,
            Readiness::NotEnrolled,
            Health::Unknown,
        ),
        SyntheticEntry::new(
            2,
            ServiceClass::Application,
            Readiness::SyntheticOnly,
            Health::Reviewed,
        ),
        SyntheticEntry::new(
            3,
            ServiceClass::Infrastructure,
            Readiness::ContractUnverified,
            Health::Unknown,
        ),
    ];
    let [Ok(a), Ok(b), Ok(c)] = rows else {
        eprintln!("Invalid synthetic fixture.");
        return std::process::ExitCode::FAILURE;
    };
    match render_preview(&[a, b, c]) {
        Ok(report) => {
            print!("{report}");
            std::process::ExitCode::SUCCESS
        }
        Err(_) => {
            eprintln!("Synthetic report unavailable.");
            std::process::ExitCode::FAILURE
        }
    }
}
