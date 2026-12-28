// SPDX-License-Identifier: GPL-3.0-only
//! Made-up accounts and keys only.

use goreecloud_vault_codes::{Code, Function, MOST_POINTS, Other, Problem, Typed, Unreadable};
use goreecloud_vault_codes::{find, read, typed};
use qrcodegen_no_heap::{Mask, QrCode, QrCodeEcc, Version};
use zeroize::Zeroizing;

const KEY: &str = "JBSWY3DPEHPK3PXPJBSWY3DP";
const LINK: &str = "otpauth://totp/Example%20Mail:ada%2Bcodes@mail.example?secret=JBSWY3DPEHPK3PXPJBSWY3DP&issuer=Example%20Mail";

fn code(key: &[u8], function: Function, digits: u8, seconds: u16) -> Result<Code, Problem> {
    let key = Zeroizing::new(key.to_vec());
    Code::new(["Example", "ada"], key, function, digits, seconds)
}

fn problem(link: &str) -> Option<Problem> {
    read(link).err()
}

/// The examples in appendix B of RFC 6238.
#[test]
fn the_codes_are_those_of_the_standard() {
    let key = b"1234567890123456789012345678901234567890123456789012345678901234";
    let times = [
        59,
        1_111_111_109,
        1_111_111_111,
        1_234_567_890,
        2_000_000_000,
        20_000_000_000,
    ];
    for (function, length, codes) in [
        (
            Function::Sha1,
            20,
            [
                "94287082", "07081804", "14050471", "89005924", "69279037", "65353130",
            ],
        ),
        (
            Function::Sha256,
            32,
            [
                "46119246", "68084774", "67062674", "91819424", "90698825", "77737706",
            ],
        ),
        (
            Function::Sha512,
            64,
            [
                "90693936", "25091201", "99943326", "93441116", "38618901", "47863826",
            ],
        ),
    ] {
        let code = code(&key[..length], function, 8, 30).unwrap();
        for (time, expected) in times.into_iter().zip(codes) {
            assert_eq!(*code.at(time).now, expected, "{function:?} at {time}");
        }
    }
}

#[test]
fn a_moment_knows_when_it_ends_and_what_comes_next() {
    let code = code(b"0123456789", Function::Sha1, 6, 30).unwrap();
    let moment = code.at(89);
    assert_eq!((moment.until, moment.now.len()), (90, 6));
    assert!(*code.at(60).now == *moment.now && *code.at(90).now == *moment.next);
    assert_eq!(code.at(90).until, 120);
}

#[test]
fn only_sensible_settings_are_taken() {
    let with = |length: usize, digits, seconds| {
        let key = vec![7; length];
        code(&key, Function::Sha1, digits, seconds).err()
    };
    for (length, digits, seconds) in [(10, 6, 30), (128, 8, 15), (20, 7, 300)] {
        assert_eq!(with(length, digits, seconds), None);
    }
    assert_eq!(with(9, 6, 30), Some(Problem::Key));
    assert_eq!(with(129, 6, 30), Some(Problem::Key));
    for (digits, seconds) in [(5, 30), (9, 30), (6, 14), (6, 301), (6, 0)] {
        assert_eq!(with(20, digits, seconds), Some(Problem::Setting));
    }
}

#[test]
fn reads_what_websites_show() {
    let code = read(LINK).unwrap();
    assert_eq!(code.service(), "Example Mail");
    assert_eq!(code.account(), "ada+codes@mail.example");
    assert_eq!((code.digits(), code.seconds()), (6, 30));
    assert_eq!(code.function(), Function::Sha1);
    let same = |link: &str| read(link).ok().is_some_and(|other| other.same_as(&code));
    for link in [
        "OTPAUTH://TOTP/ada?SECRET=jbswy3dpehpk3pxpjbswy3dp",
        "  otpauth://totp/ada?secret=JBSWY3DPEHPK3PXPJBSWY3DP=======&digits=6&period=30\n",
        "otpauth://totp/ada?&secret=JBSWY3DPEHPK3PXPJBSWY3DP&&algorithm=SHA1",
        "otpauth://totp/ada?secret=JBSWY3DPEHPK3PXPJBSWY3DP&algorithm=sha-1#top",
    ] {
        assert!(same(link), "{link}");
    }
    for other in [
        "algorithm=SHA256",
        "algorithm=SHA512",
        "digits=8",
        "period=60",
    ] {
        assert!(!same(&format!("{LINK}&{other}")), "{other}");
    }
}

#[test]
fn takes_the_names_as_they_are_meant() {
    let names = |link: &str| {
        let link = format!("otpauth://totp/{link}secret={KEY}");
        let code = read(&link).unwrap();
        (code.service().to_owned(), code.account().to_owned())
    };
    let both = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    assert_eq!(names("ada?"), both("ada", ""));
    assert_eq!(names("Shop:%20ada?"), both("Shop", "ada"));
    assert_eq!(names("Shop%3Aada?"), both("Shop", "ada"));
    assert_eq!(names("ada?issuer=Shop&"), both("Shop", "ada"));
    assert_eq!(names("ada?issuer=Small+Shop&"), both("Small Shop", "ada"));
    assert_eq!(names("Old:ada?issuer=New&"), both("New", "ada"));
    assert_eq!(names("Shop:ada?issuer=&"), both("Shop", "ada"));
    assert_eq!(names("Shop:?"), both("Shop", ""));
}

#[test]
fn whatever_is_unclear_is_refused() {
    let with = |rest: &str| problem(&format!("{LINK}{rest}"));
    let bare = |rest: &str| problem(&format!("otpauth://totp/{rest}"));
    // A second key could be somebody else's.
    let twice = Some(Problem::Unclear);
    assert_eq!(with(&format!("&secret={KEY}")), twice);
    assert_eq!(with("&issuer=Other"), twice);
    assert_eq!(with("&digits=6&Digits=8"), twice);
    assert_eq!(with("&digits"), twice);
    assert_eq!(bare("ada"), twice);
    assert_eq!(bare("ada?issuer=Shop"), twice);
    assert_eq!(bare(&format!("a%4?secret={KEY}")), twice);
    assert_eq!(bare(&format!("a%zz?secret={KEY}")), twice);
    assert_eq!(bare(&format!("a%+1?secret={KEY}")), twice);
    assert_eq!(bare(&format!("a%ff?secret={KEY}")), twice);
    assert_eq!(problem(&format!("otpauth://steam/a?secret={KEY}")), twice);
    assert_eq!(with(&format!("&image={}", "a".repeat(2048))), twice);
    assert_eq!(with("&algorithm=MD5"), Some(Problem::Function));
    for setting in [
        "digits=5",
        "digits=+6",
        "digits=",
        "digits=1000",
        "period=0",
        "period=-30",
    ] {
        assert_eq!(with(&format!("&{setting}")), Some(Problem::Setting));
    }
    let hidden = Some(Problem::Name);
    assert_eq!(bare(&format!("a%E2%80%AEb?secret={KEY}")), hidden);
    assert_eq!(bare(&format!("a%0Ab?secret={KEY}")), hidden);
    let long = "a".repeat(201);
    assert_eq!(bare(&format!("{long}?secret={KEY}")), hidden);
    assert_eq!(
        bare(&format!("%20:%20?secret={KEY}")),
        Some(Problem::NoName)
    );
    let hotp = LINK.replace("totp", "hotp") + "&counter=1";
    assert_eq!(problem(&hotp), Some(Problem::Counts));
    // A setting that nobody knows changes nothing, whatever it says.
    assert_eq!(with("&image=https%3A%2F%2Fbad.example%2Fa&lock=%zz"), None);
}

#[test]
fn says_what_other_codes_are_for() {
    for (text, what) in [
        ("WIFI:T:WPA;S:Example;P:made-up;;", Other::WiFi),
        ("https://example.org/otpauth://totp/", Other::Website),
        ("FIDO:/0123", Other::Passkey),
        ("otpauth-migration://offline?data=AA", Other::Export),
        ("", Other::Unknown),
        ("BEGIN:VCARD", Other::Unknown),
        ("otpaut\u{fffd}://", Other::Unknown),
    ] {
        assert_eq!(problem(text), Some(Problem::Other(what)), "{text}");
    }
}

#[test]
fn a_typed_key_may_look_as_websites_print_it() {
    let with = |key: &str| {
        let typed_one = Typed {
            service: "Shop".into(),
            key: Zeroizing::new(key.into()),
            ..Typed::default()
        };
        typed(&typed_one)
    };
    let plain = with(KEY).unwrap();
    for key in [
        "jbsw y3dp ehpk 3pxp jbsw y3dp",
        " JBSW-Y3DP-EHPK-3PXP-JBSW-Y3DP ",
        "JBSWY3DPEHPK3PXPJBSWY3DP=",
    ] {
        assert!(with(key).unwrap().same_as(&plain), "{key}");
    }
    for wrong in [
        "",
        "    ",
        "JBSW",
        "JBSWY3DPEHPK3PX1",
        "JBSWY3DPEHPK3PX0",
        "JBSWY3DPEHPK3PXPJ",
        "JBSW=Y3DPEHPK3PXP",
        "JBSWY3DPEHPK3PXé",
    ] {
        assert_eq!(with(wrong).err(), Some(Problem::Key), "{wrong}");
    }
}

#[test]
fn the_bytes_have_one_form() {
    let mut code = code(b"0123456789", Function::Sha256, 8, 60).unwrap();
    code.changed = 0x0102;
    let hex =
        |code: &Code| -> String { code.to_bytes().iter().map(|b| format!("{b:02x}")).collect() };
    let start = "474356430101020 83c000201000000000000".replace(' ', "");
    let names = "07004578616d706c65030061 6461".replace(' ', "");
    let key = "0a0030313233343536373839";
    assert_eq!(hex(&code), format!("{start}{names}{key}0000"));
    let mut with_login = code.clone();
    with_login.login = Some([9; 24]);
    assert_eq!(
        hex(&with_login),
        format!("{start}{names}{key}1800{}", "09".repeat(24))
    );
    for one in [&code, &with_login] {
        assert!(Code::from_bytes(&one.to_bytes()) == Ok(one.clone()));
    }
    let bytes = with_login.to_bytes();
    for length in 0..bytes.len() {
        assert!(Code::from_bytes(&bytes[..length]).is_err(), "{length}");
    }
    let damaged = Some(Unreadable::Damaged);
    let longer = [&bytes[..], &[0]].concat();
    assert_eq!(Code::from_bytes(&longer).err(), damaged);
    let with = |at: usize, byte: u8| {
        let mut other = bytes.to_vec();
        other[at] = byte;
        Code::from_bytes(&other).err()
    };
    assert_eq!(with(4, 2), Some(Unreadable::Newer));
    for (at, byte) in [
        (0, 0),
        (4, 0),
        (5, 2),
        (6, 0),
        (6, 4),
        (7, 9),
        (8, 0),
        (20, b' '),
        (20, 0),
        (44, 23),
    ] {
        assert_eq!(with(at, byte), damaged, "byte {at} as {byte}");
    }
}

/// A square code as a picture: so many points for each square.
fn picture(text: &str, scale: usize, turned: bool) -> (usize, Vec<u8>) {
    let (mut a, mut b) = (
        vec![0; Version::MAX.buffer_len()],
        vec![0; Version::MAX.buffer_len()],
    );
    let quality = QrCodeEcc::Medium;
    let (from, to) = (Version::MIN, Version::MAX);
    let code =
        QrCode::encode_text(text, &mut a, &mut b, quality, from, to, None::<Mask>, true).unwrap();
    let side = (usize::try_from(code.size()).unwrap() + 8) * scale;
    let at = |v: usize| i32::try_from(v / scale).unwrap() - 4;
    let points =
        (0..side * side).map(
            |n| match code.get_module(at(n % side), at(n / side)) != turned {
                true => 20,
                false => 235,
            },
        );
    (side, points.collect())
}

#[test]
fn finds_the_code_in_a_picture() {
    for (scale, turned) in [(3, false), (8, false), (6, true)] {
        let (side, points) = picture(LINK, scale, turned);
        let found = find(side, side, &points).unwrap();
        assert_eq!(*found, LINK);
        assert!(read(&found).is_ok());
    }
}

#[test]
fn a_picture_without_one_clear_code_gives_nothing() {
    let (side, points) = picture(LINK, 4, false);
    assert!(find(side, side, &vec![255; side * side]).is_none());
    assert!(find(side, side, &points[1..]).is_none());
    assert!(find(0, 0, &[]).is_none());
    assert!(find(usize::MAX, 2, &points).is_none());
    let many = MOST_POINTS / 2 + 1;
    assert!(find(2, many, &vec![0; 2 * many]).is_none());
    // Two codes side by side: nobody can say which one was meant.
    let (other_side, other) = picture(
        "https://example.org/another/made/up/address/that/is/long",
        4,
        false,
    );
    let high = side.max(other_side);
    let wide = side + other_side;
    let mut both = vec![255; wide * high];
    for (offset, side, points) in [(0, side, &points), (side, other_side, &other)] {
        for (row, line) in points.chunks(side).enumerate() {
            both[row * wide + offset..][..side].copy_from_slice(line);
        }
    }
    assert!(find(wide, high, &both).is_none());
}

/// Nothing that a picture holds may end the app.
#[test]
fn spoiled_pictures_are_survived() {
    let (side, points) = picture(LINK, 4, false);
    let mut random = 1_u64;
    let mut next = || {
        random = random
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        random >> 33
    };
    for round in 0..300 {
        let mut spoiled = points.clone();
        for _ in 0..(round * 40) {
            let at = usize::try_from(next()).unwrap() % spoiled.len();
            spoiled[at] = u8::try_from(next() % 256).unwrap();
        }
        let wide = side - usize::try_from(next() % 3).unwrap();
        let found = find(wide, side, &spoiled[..wide * side]);
        assert!(found.is_none_or(|text| *text == LINK));
    }
}
