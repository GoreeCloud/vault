// SPDX-License-Identifier: GPL-3.0-only
//! Reads lines of a time and a link, and prints the code of that moment. For
//! `qualification/codes/compare.py`, which works them out by itself.

fn main() {
    for line in std::io::stdin().lines() {
        let line = line.expect("a line of text");
        let (time, link) = line.split_once(' ').expect("a time and a link");
        let time = time.parse().expect("seconds since 1970");
        match goreecloud_vault_codes::read(link) {
            Ok(code) => println!("{}", *code.at(time).now),
            Err(why) => println!("{why:?}"),
        }
    }
}
