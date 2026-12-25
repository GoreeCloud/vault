// SPDX-License-Identifier: GPL-3.0-only
//! Which terminal a program belongs to, and asking the person who sits there.

use crate::Done;
use goreecloud_vault_app::vault::Secret;
use std::io::{BufRead, IsTerminal, Write};

/// Everything that was started from one login or one window of a terminal. A
/// vault that was opened in one is not open in another, so that a program that
/// runs somewhere else as the same user cannot use it.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Terminal {
    session: u32,
    /// Numbers of programs come back, but not together with the same start.
    start: u64,
}

fn facts(process: u32) -> Option<Vec<String>> {
    let text = std::fs::read_to_string(format!("/proc/{process}/stat")).ok()?;
    // The name of the program is in brackets, and can have anything in it.
    let (_, rest) = text.rsplit_once(") ")?;
    Some(rest.split(' ').map(str::to_owned).collect())
}

impl Terminal {
    pub fn of(process: u32) -> Option<Self> {
        let session = facts(process)?.get(3)?.parse().ok()?;
        let start = facts(session)?.get(19)?.parse().ok()?;
        Some(Self { session, start })
    }
}

/// Where answers come from.
#[derive(Clone, Copy)]
pub struct Person {
    /// From standard input, one line each, for scripts and tests.
    pub lines: bool,
    /// Agreed to everything beforehand.
    pub yes: bool,
}

impl Person {
    fn line() -> Done<Secret> {
        let mut line = Secret::new(String::with_capacity(4096));
        match std::io::stdin().lock().read_line(&mut line) {
            Ok(1..) => Ok(Secret::new(line.trim_end_matches(['\r', '\n']).into())),
            _ => Err("There was no answer.".into()),
        }
    }

    /// Something that nobody around should see.
    pub fn secret(self, question: &str) -> Done<Secret> {
        if self.lines {
            return Self::line();
        }
        let typed = rpassword::prompt_password(format!("{question}: "));
        typed.map(Secret::new).map_err(|_| {
            "There is no terminal to ask in. With --stdin, answers come from standard input.".into()
        })
    }

    pub fn text(self, question: &str) -> Done<Secret> {
        if !self.lines {
            if !std::io::stdin().is_terminal() {
                return Err(format!("There is nobody to ask: {question}"));
            }
            eprint!("{question}: ");
            let _ = std::io::stderr().flush();
        }
        Self::line()
    }

    pub fn agrees(self, question: &str) -> Done<()> {
        if self.yes {
            return Ok(());
        }
        let answer = self.text(&format!("{question} [y/N]"))?;
        match matches!(&**answer, "y" | "Y" | "yes") {
            true => Ok(()),
            false => Err("Nothing was done.".into()),
        }
    }
}

/// Text from somebody else, without anything that could change the terminal.
pub fn calm(text: &str) -> String {
    let hidden = goreecloud_vault_records::hidden;
    text.chars()
        .map(|c| if hidden(c) { ' ' } else { c })
        .collect()
}

/// The same, and too short to look like something that Vault says.
pub fn plain(text: &str) -> String {
    let mut text: String = calm(text).chars().take(300).collect();
    text.truncate(text.trim_end().len());
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_program_belongs_to_a_terminal() {
        let mine = Terminal::of(std::process::id());
        assert!(mine.is_some());
        assert_eq!(mine, Terminal::of(std::process::id()));
        assert_eq!(Terminal::of(u32::MAX), None);
    }

    #[test]
    fn words_of_others_stay_words() {
        assert_eq!(plain("a\u{1b}[2J\nb\u{202e}c "), "a [2J b c");
        assert_eq!(plain(&"x".repeat(999)).len(), 300);
    }
}
