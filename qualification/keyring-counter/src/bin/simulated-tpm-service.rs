// SPDX-License-Identifier: GPL-3.0-only
//! Keyring's counter service with a simulated TPM, as a program of its own that
//! the tests can kill. TEST ONLY. It cannot use a real TPM: it only asks for
//! access to a simulated one, and Keyring's code checks that.

use keyring_counter_service::server::Server;
use keyring_counter_service::service::Policy;
use keyring_tpm_counter_qualification::device::Access;
use keyring_tpm_counter_qualification::ledger::WriteLimit;
use keyring_tpm_service::{TpmCounter, why_not};
use std::path::Path;
use std::process::ExitCode;

fn run(words: &[String]) -> Result<(), String> {
    let number = |text: &String| text.parse::<u32>().map_err(|_| "a number was expected");
    let [task, folder, port, warn, stop, user] = words else {
        return Err("<set-up | forget | serve> <folder> <port> <warn at> <stop at> <user>".into());
    };
    let folder = Path::new(folder);
    let access = Access::simulated(&format!("swtpm:host=127.0.0.1,port={}", number(port)?));
    let access = access.map_err(why_not)?;
    let limit = WriteLimit::new(number(warn)?.into(), number(stop)?.into()).ok_or("no limit")?;
    match task.as_str() {
        "set-up" => TpmCounter::set_up(folder, &access, limit),
        "forget" => TpmCounter::forget(folder, &access).map(drop),
        "serve" => {
            let policy = Policy::new([number(user)?]).ok_or("not a user")?;
            let counter = TpmCounter::open(folder, &access, limit)?;
            let mut server = Server::start(folder, counter, policy)?;
            println!("Ready.");
            loop {
                server.serve_one().map_err(|error| error.to_string())?;
            }
        }
        _ => Err("unknown task".into()),
    }
}

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    match run(&words) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
