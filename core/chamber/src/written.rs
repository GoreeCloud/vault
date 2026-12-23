// SPDX-License-Identifier: GPL-3.0-only
//! 128 bits as a person writes them down and types them back: eight groups of
//! four symbols with a built-in check.
//!
//! The check finds typing mistakes. It covers the kind too, so that a recovery
//! key is never taken for something else, or the other way around.

use blake2::{Blake2b512, Digest};
use zeroize::Zeroizing;

/// Letters and digits that are hard to confuse (Crockford's Base32).
pub const SYMBOLS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

fn check(kind: &[u8; 8], bytes: &[u8]) -> [u8; 4] {
    let hash = Blake2b512::new()
        .chain_update(kind)
        .chain_update(bytes)
        .finalize();
    [hash[0], hash[1], hash[2], hash[3]]
}

pub fn write(kind: &[u8; 8], bytes: &[u8; 16]) -> Zeroizing<String> {
    let mut bits = Zeroizing::new([0; 20]);
    bits[..16].copy_from_slice(bytes);
    bits[16..].copy_from_slice(&check(kind, bytes));
    let mut out = Zeroizing::new(String::with_capacity(39));
    for at in 0..32 {
        if at > 0 && at % 4 == 0 {
            out.push('-');
        }
        let value = (0..5).fold(0, |value, n| {
            let bit = at * 5 + n;
            value << 1 | (bits[bit / 8] >> (7 - bit % 8) & 1)
        });
        out.push(SYMBOLS[usize::from(value)].into());
    }
    out
}

/// Accepts small letters, spaces, any grouping, and O, I and L for 0 and 1.
pub fn read(kind: &[u8; 8], text: &str) -> Option<Zeroizing<[u8; 16]>> {
    let mut bits = Zeroizing::new([0_u8; 20]);
    let mut count = 0;
    for symbol in text.chars().filter(|c| !matches!(c, '-' | ' ')) {
        let symbol = match symbol.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            other => other,
        };
        let value = SYMBOLS.iter().position(|&s| char::from(s) == symbol)?;
        for n in 0..5 {
            let bit = count * 5 + n;
            *bits.get_mut(bit / 8)? |= (value as u8 >> (4 - n) & 1) << (7 - bit % 8);
        }
        count += 1;
    }
    let mut bytes = Zeroizing::new([0; 16]);
    bytes.copy_from_slice(&bits[..16]);
    (count == 32 && check(kind, &*bytes) == bits[16..]).then_some(bytes)
}
