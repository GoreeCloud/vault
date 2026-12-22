// SPDX-License-Identifier: GPL-3.0-only
use goreecloud_vault_trial::{Console, run};
use std::io::{BufRead, IsTerminal, Write};
use std::path::Path;
use std::process::ExitCode;
use zeroize::Zeroizing;

struct Terminal;

impl Console for Terminal {
    fn say(&mut self, text: &str) {
        println!("{text}");
    }

    fn ask(&mut self, prompt: &str) -> Option<Zeroizing<String>> {
        print!("{prompt}");
        std::io::stdout().flush().ok()?;
        let mut line = Zeroizing::new(String::with_capacity(256));
        match std::io::stdin().lock().read_line(&mut line) {
            Ok(1..) => Some(line.trim_end_matches(['\r', '\n']).to_owned().into()),
            _ => None,
        }
    }

    fn ask_hidden(&mut self, prompt: &str) -> Option<Zeroizing<String>> {
        rpassword::prompt_password(prompt).ok().map(Zeroizing::new)
    }
}

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let [folder] = &arguments[..] else {
        eprintln!("Usage: vault-trial <folder>\nIt makes the folder if there is none yet.");
        return ExitCode::from(2);
    };
    if !std::io::stdin().is_terminal() {
        eprintln!("Please run this in a terminal.");
        return ExitCode::from(2);
    }
    match run(&mut Terminal, Path::new(folder)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
