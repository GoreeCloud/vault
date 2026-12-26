// SPDX-License-Identifier: GPL-3.0-only
//! What the window remembers of setting up and of the tips, and the picture that
//! puts a page out of focus behind a tip.

use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::path::PathBuf;

/// How far somebody is. It says nothing about what is in the vault, and has to be
/// known before the vault is open. A wrong file only means a new beginning.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Progress {
    pub step: i32,
    pub tip: i32,
    pub begun: bool,
}

pub struct Memory(pub PathBuf);

impl Memory {
    pub fn read(&self) -> Progress {
        let text = std::fs::read_to_string(&self.0).unwrap_or_default();
        let mut found = Progress::default();
        for (name, value) in text.lines().filter_map(|line| line.split_once(' ')) {
            let number = |most| value.parse().ok().filter(|n| (0..=most).contains(n));
            match name {
                "step" => found.step = number(5).unwrap_or(0),
                "tip" => found.tip = number(3).unwrap_or(0),
                "begun" => found.begun = value == "true",
                _ => {}
            }
        }
        found
    }

    /// If it cannot be stored, somebody only sees the same page once more.
    pub fn write(&self, now: Progress) {
        let Progress { step, tip, begun } = now;
        let _ = std::fs::write(&self.0, format!("step {step}\ntip {tip}\nbegun {begun}\n"));
    }
}

/// In pixels of the screen.
#[derive(Clone, Copy, Debug)]
pub struct Hole {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub round: f32,
}

impl Hole {
    /// From 0 outside to 1 inside, with a soft edge of one pixel.
    fn shows(&self, x: f32, y: f32) -> f32 {
        let middle = (
            (self.left + self.right) / 2.0,
            (self.top + self.bottom) / 2.0,
        );
        let half = (
            (self.right - self.left) / 2.0,
            (self.bottom - self.top) / 2.0,
        );
        let round = self.round.min(half.0).min(half.1);
        let far = (
            (x - middle.0).abs() - half.0 + round,
            (y - middle.1).abs() - half.1 + round,
        );
        let outside = far.0.max(0.0).hypot(far.1.max(0.0)) + far.0.max(far.1).min(0.0) - round;
        (0.5 - outside).clamp(0.0, 1.0)
    }
}

const DIM: [f32; 3] = [11.0, 18.0, 42.0];
const SHADE: f32 = 0.84;

type Small = Vec<[f32; 3]>;

/// One pass in each direction, over this many neighbors on both sides.
fn soften(from: &Small, wide: usize, high: usize, reach: usize) -> Small {
    let pass = |from: &Small, along: &dyn Fn(usize, usize, isize) -> usize| -> Small {
        let span = reach as isize;
        let mut to = Vec::with_capacity(from.len());
        for y in 0..high {
            for x in 0..wide {
                let mut sum = [0.0; 3];
                for step in -span..=span {
                    let seen = from[along(x, y, step)];
                    for (sum, seen) in sum.iter_mut().zip(seen) {
                        *sum += seen;
                    }
                }
                to.push(sum.map(|sum| sum / (2 * reach + 1) as f32));
            }
        }
        to
    };
    let near = |at: usize, step: isize, end: usize| at.saturating_add_signed(step).min(end - 1);
    let across = pass(from, &|x, y, step| y * wide + near(x, step, wide));
    pass(&across, &|x, y, step| near(y, step, high) * wide + x)
}

/// The page out of focus and in the shade, with a hole for one button. The text cannot
/// be read any more, but the large name at the top can still be guessed. So this is no
/// protection, and there is no tip while a secret is shown.
pub fn veil(
    page: &SharedPixelBuffer<Rgba8Pixel>,
    hole: Hole,
    scale: f32,
) -> SharedPixelBuffer<Rgba8Pixel> {
    let (wide, high) = (page.width() as usize, page.height() as usize);
    let mut made = SharedPixelBuffer::<Rgba8Pixel>::new(page.width(), page.height());
    if wide == 0 || high == 0 {
        return made;
    }
    // Blurring a small picture is quick, and enlarging it blurs it once more.
    let part = ((4.0 * scale) as usize).max(1);
    let (few, rows) = (wide.div_ceil(part), high.div_ceil(part));
    let seen = page.as_slice();
    let mut small = Vec::with_capacity(few * rows);
    for row in 0..rows {
        for column in 0..few {
            let (mut sum, mut count) = ([0.0; 3], 0.0);
            for y in (row * part..high).take(part) {
                for pixel in seen[y * wide + column * part..(y + 1) * wide]
                    .iter()
                    .take(part)
                {
                    for (sum, seen) in sum.iter_mut().zip([pixel.r, pixel.g, pixel.b]) {
                        *sum += f32::from(seen);
                    }
                    count += 1.0;
                }
            }
            small.push(sum.map(|sum| sum / count));
        }
    }
    let small = soften(&soften(&small, few, rows, 1), few, rows, 1);
    let place = |at: usize, count: usize| {
        let at = ((at as f32 + 0.5) / part as f32 - 0.5).max(0.0);
        let first = (at as usize).min(count - 1);
        (first, (first + 1).min(count - 1), at - at.floor())
    };
    let columns: Vec<_> = (0..wide).map(|x| place(x, few)).collect();
    for (y, line) in made.make_mut_slice().chunks_exact_mut(wide).enumerate() {
        let (above, below, down) = place(y, rows);
        for (x, (pixel, &(left, right, along))) in line.iter_mut().zip(&columns).enumerate() {
            let color: [f32; 3] = std::array::from_fn(|n| {
                let across = |row: usize| {
                    let (a, b) = (small[row * few + left][n], small[row * few + right][n]);
                    a + (b - a) * along
                };
                let (a, b) = (across(above), across(below));
                (a + (b - a) * down) * (1.0 - SHADE) + DIM[n] * SHADE
            });
            let open = hole.shows(x as f32 + 0.5, y as f32 + 0.5);
            let [r, g, b] = color.map(|part| part as u8);
            *pixel = Rgba8Pixel::new(r, g, b, (255.0 * (1.0 - open)) as u8);
        }
    }
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_is_kept_and_a_wrong_file_means_a_new_beginning() {
        let folder = std::env::temp_dir().join(format!("vault-guide-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let memory = Memory(folder.join("guide.txt"));
        assert_eq!(memory.read(), Progress::default());
        let now = Progress {
            step: 3,
            tip: 2,
            begun: true,
        };
        memory.write(now);
        assert_eq!(memory.read(), now);
        for wrong in ["", "step 6\ntip -1\nbegun yes\n", "step\n\n\u{1F512} 1"] {
            std::fs::write(&memory.0, wrong).unwrap();
            assert_eq!(memory.read(), Progress::default(), "{wrong:?}");
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Black and white lines next to each other, as the strokes of letters are.
    fn letters(stroke: usize) -> SharedPixelBuffer<Rgba8Pixel> {
        let mut page = SharedPixelBuffer::new(200, 120);
        for (n, pixel) in page.make_mut_slice().iter_mut().enumerate() {
            let dark = (n % 200 / stroke).is_multiple_of(2);
            let light = if dark { 0 } else { 255 };
            *pixel = Rgba8Pixel::new(light, light, light, 255);
        }
        page
    }

    #[test]
    fn only_the_button_can_be_seen_through_the_veil() {
        let hole = Hole {
            left: 40.0,
            top: 30.0,
            right: 100.0,
            bottom: 70.0,
            round: 18.0,
        };
        let made = veil(&letters(2), hole, 1.0);
        let at = |x: usize, y: usize| made.as_slice()[y * 200 + x];
        assert_eq!(at(70, 50).a, 0, "the button is covered");
        assert_eq!(at(41, 50).a, 0);
        assert_eq!(at(41, 31).a, 255, "the corners are not round");
        for (x, y) in [(0, 0), (199, 119), (38, 50), (102, 50), (70, 28), (70, 72)] {
            assert_eq!(at(x, y).a, 255, "{x} {y}");
        }
        for stroke in 1..=5 {
            let made = veil(&letters(stroke), hole, 1.0);
            let line = &made.as_slice()[90 * 200 + 110..90 * 200 + 190];
            let low = line.iter().map(|pixel| pixel.r).min().unwrap();
            let high = line.iter().map(|pixel| pixel.r).max().unwrap();
            assert!(high - low <= 5, "{stroke}: it can be read, {low} to {high}");
            assert!(high < 60, "{stroke}: it is not in the shade");
        }
    }

    #[test]
    fn the_smallest_pictures_are_no_trouble() {
        let hole = Hole {
            left: 0.0,
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
            round: 18.0,
        };
        for (wide, high) in [(0, 0), (1, 1), (3, 1), (1, 9)] {
            let made = veil(&SharedPixelBuffer::new(wide, high), hole, 2.0);
            assert_eq!((made.width(), made.height()), (wide, high));
        }
    }
}
