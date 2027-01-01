// SPDX-License-Identifier: GPL-3.0-only
//! A square code from a picture: from a file that somebody chose, or from what they
//! copied. The picture is foreign and a secret: whoever has it can make the codes.

use arboard::Clipboard;
use goreecloud_vault_app::codes::{MOST_POINTS, find};
use goreecloud_vault_app::vault::Secret;
use image::{DynamicImage, ImageReader};
use std::io::{BufReader, Read, Seek};
use zeroize::Zeroize;

/// No picture of a website needs more.
const MOST_BYTES: u64 = 64 << 20;
const MOST_TEXT: usize = 4_096;
const NO_CODE: &str = "Vault found no square code in that picture, or more than one.";
const NO_PICTURE: &str = "Vault cannot read that picture. Choose a PNG or JPEG file.";
const NOTHING_COPIED: &str =
    "Nothing that Vault can use was copied. Copy a picture of the square code, or its link.";

/// How light each point is. What can be seen through counts as white paper.
fn grey(points: &[u8]) -> Vec<u8> {
    let light = |point: &[u8; 4]| {
        let [red, green, blue, solid] = point.map(u32::from);
        let light = (299 * red + 587 * green + 114 * blue) / 1_000;
        ((light * solid + 255 * (255 - solid)) / 255) as u8
    };
    points.as_chunks().0.iter().map(light).collect()
}

fn look(wide: usize, high: usize, mut points: Vec<u8>) -> Result<Secret, &'static str> {
    let mut light = grey(&points);
    points.zeroize();
    let text = find(wide, high, &light);
    light.zeroize();
    text.ok_or(NO_CODE)
}

fn into_points(picture: DynamicImage) -> (usize, usize, Vec<u8>) {
    let (wide, high) = (picture.width(), picture.height());
    let points = picture.to_rgba8().into_raw();
    picture.into_bytes().zeroize();
    (wide as usize, high as usize, points)
}

/// What the square code in this file says.
pub fn read(file: impl Read + Seek, length: u64) -> Result<Secret, &'static str> {
    if length > MOST_BYTES {
        return Err("That file is too large. Take a screenshot of the square code alone.");
    }
    let reader = ImageReader::new(BufReader::new(file)).with_guessed_format();
    let reader = reader.map_err(|_| NO_PICTURE)?;
    // It refuses a picture that would need more memory than a computer can spare.
    let mut picture = reader.decode().map_err(|_| NO_PICTURE)?;
    let points = u64::from(picture.width()) * u64::from(picture.height());
    if points > MOST_POINTS as u64 {
        let less = (MOST_POINTS as f64 / points as f64).sqrt();
        let side = |side: u32| ((f64::from(side) * less) as u32).max(1);
        let small = picture.thumbnail_exact(side(picture.width()), side(picture.height()));
        std::mem::replace(&mut picture, small)
            .into_bytes()
            .zeroize();
    }
    let (wide, high, points) = into_points(picture);
    look(wide, high, points)
}

/// What somebody copied: a picture first, because a browser can add its address.
pub fn copied() -> Result<Secret, &'static str> {
    const NO_CLIPBOARD: &str =
        "This desktop does not let Vault see what was copied. Choose a picture, or type the key.";
    let mut clipboard = Clipboard::new().map_err(|_| NO_CLIPBOARD)?;
    if let Ok(picture) = clipboard.get_image() {
        return look(picture.width, picture.height, picture.bytes.into_owned());
    }
    let text = Secret::new(clipboard.get_text().map_err(|_| NOTHING_COPIED)?);
    match text.trim() {
        "" => Err(NOTHING_COPIED),
        line if line.len() > MOST_TEXT => Err(NOTHING_COPIED),
        line => Ok(Secret::new(line.into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgba, RgbaImage};
    use qrcodegen_no_heap::{Mask, QrCode, QrCodeEcc, Version};
    use std::io::Cursor;

    const LINK: &str = "otpauth://totp/Example:ada?secret=JBSWY3DPEHPK3PXPJBSWY3DP";

    fn drawn(size: u32, dark: Rgba<u8>, light: Rgba<u8>) -> RgbaImage {
        let most = Version::new(10);
        let mut work = vec![0; most.buffer_len()];
        let mut made = vec![0; most.buffer_len()];
        let code = QrCode::encode_text(
            LINK,
            &mut work,
            &mut made,
            QrCodeEcc::Medium,
            Version::MIN,
            most,
            None::<Mask>,
            true,
        )
        .unwrap();
        let side = code.size() as u32 + 8;
        RgbaImage::from_fn(side * size, side * size, |x, y| {
            let at = |p: u32| (p / size) as i32 - 4;
            if code.get_module(at(x), at(y)) {
                dark
            } else {
                light
            }
        })
    }

    fn file(picture: RgbaImage, format: ImageFormat) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        let picture = DynamicImage::from(picture);
        let picture = match format {
            ImageFormat::Jpeg => DynamicImage::from(picture.to_rgb8()),
            _ => picture,
        };
        picture.write_to(&mut bytes, format).unwrap();
        bytes.into_inner()
    }

    fn says(bytes: &[u8]) -> Result<String, &'static str> {
        read(Cursor::new(bytes), bytes.len() as u64).map(|text| text.to_string())
    }

    const INK: Rgba<u8> = Rgba([13, 21, 48, 255]);
    const PAPER: Rgba<u8> = Rgba([255, 255, 255, 255]);

    #[test]
    fn a_square_code_is_read_from_both_kinds_of_files() {
        for format in [ImageFormat::Png, ImageFormat::Jpeg] {
            assert_eq!(
                says(&file(drawn(6, INK, PAPER), format)),
                Ok(LINK.to_owned())
            );
        }
        // A website in dark, and one whose picture has no ground of its own.
        let dark = drawn(6, PAPER, INK);
        assert_eq!(says(&file(dark, ImageFormat::Png)), Ok(LINK.to_owned()));
        let clear = drawn(6, INK, Rgba([0, 0, 0, 0]));
        assert_eq!(says(&file(clear, ImageFormat::Png)), Ok(LINK.to_owned()));
    }

    #[test]
    fn a_picture_with_too_many_points_is_made_smaller() {
        let large = drawn(110, INK, PAPER);
        assert!(large.len() / 4 > MOST_POINTS);
        assert_eq!(says(&file(large, ImageFormat::Png)), Ok(LINK.to_owned()));
    }

    #[test]
    fn what_is_no_picture_of_one_code_is_refused() {
        let empty = RgbaImage::from_pixel(300, 300, PAPER);
        assert_eq!(says(&file(empty, ImageFormat::Png)), Err(NO_CODE));
        let whole = file(drawn(6, INK, PAPER), ImageFormat::Png);
        for broken in [&whole[..whole.len() / 2], b"made up", b""] {
            assert_eq!(says(broken), Err(NO_PICTURE));
        }
        assert!(read(Cursor::new(&whole), MOST_BYTES + 1).is_err());
    }
}
