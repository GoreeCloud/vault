// SPDX-License-Identifier: GPL-3.0-only
//! Finding a square code in a picture, or in what a camera sees.

use rqrr::PreparedImage;
use std::panic::{AssertUnwindSafe, catch_unwind};
use zeroize::Zeroizing;

/// More than any screen has. Whoever has a larger picture makes it smaller first.
pub const MOST_POINTS: usize = 16_000_000;

/// What the square code in this picture says. `grey` has one byte for each
/// point, row by row, from black to white. `None` if there is none that can be
/// read, or if there are several that say different things.
///
/// The picture is foreign. If it makes the reader stumble, nothing was found.
pub fn find(wide: usize, high: usize, grey: &[u8]) -> Option<Zeroizing<String>> {
    let points = wide.checked_mul(high)?;
    if points == 0 || points > MOST_POINTS || points != grey.len() {
        return None;
    }
    let look = |turned: bool| {
        let light = |x: usize, y: usize| match turned {
            true => 255 - grey[y * wide + x],
            false => grey[y * wide + x],
        };
        let mut picture = PreparedImage::prepare_from_greyscale(wide, high, light);
        let found = picture.detect_grids();
        let texts = found.iter().filter_map(|grid| grid.decode().ok());
        texts.map(|(_, text)| Zeroizing::new(text)).collect()
    };
    let look = |turned| catch_unwind(AssertUnwindSafe(|| look(turned))).unwrap_or_default();
    let mut found: Vec<Zeroizing<String>> = look(false);
    if found.is_empty() {
        found = look(true); // light squares on a dark page
    }
    found.dedup();
    match found.len() {
        1 => found.pop(),
        _ => None,
    }
}
