// SPDX-License-Identifier: GPL-3.0-only
//! Reads made-up exports in the form of each product. No real one was used.

use goreecloud_vault_moving::{Brought, Item, Problem, load, read};
use goreecloud_vault_passwords::{Entry, Field};
use goreecloud_vault_records::Record;
use goreecloud_vault_records::kinds::{KIND, Kind};

/// Noon in UTC on December 23, 2026.
const NOW: u64 = 1_798_027_200;
const BITWARDEN: &str = include_str!("files/bitwarden.json");
const ONEPASSWORD: &str = include_str!("files/onepassword.json");
const PROTON: &str = include_str!("files/proton.json");

fn brought(file: &[u8]) -> Brought {
    match read(file, NOW) {
        Ok(brought) => brought,
        Err(why) => panic!("{why:?}"),
    }
}

fn refused(file: &[u8]) -> Problem {
    match read(file, NOW) {
        Ok(brought) => panic!("read as {}", brought.from),
        Err(why) => why,
    }
}

fn find<'a>(brought: &'a Brought, name: &str) -> &'a Item {
    let mut items = brought.items.iter();
    items.find(|item| item.name == name).expect(name)
}

/// Name, user name, website, note and password.
/// What a login got besides its five fields, with a star for a covered one.
fn own(all: &Brought, name: &str) -> Vec<String> {
    let item = find(all, name);
    let entry = Entry::from_bytes(&item.bytes).ok().unwrap();
    let show = |own: &goreecloud_vault_passwords::Own| {
        let star = if own.covered { "*" } else { "" };
        format!("{star}{}={}", own.name, *own.text)
    };
    entry.own().iter().map(show).collect()
}

fn login(brought: &Brought, name: &str) -> [String; 5] {
    let item = find(brought, name);
    assert_eq!(item.kind, Kind::Password, "{name}");
    let entry = Entry::from_bytes(&item.bytes).expect(name);
    Field::ALL.map(|field| entry.get(field).to_owned())
}

/// Label and text of each field. A star stands before a secret.
fn fields(brought: &Brought, name: &str, kind: Kind) -> Vec<String> {
    let item = find(brought, name);
    assert_eq!(item.kind, kind, "{name}");
    let record = Record::from_bytes(&item.bytes).expect(name);
    let fields = record.fields().iter().filter(|field| field.label != KIND);
    let star = |secret| if secret { "*" } else { "" };
    fields
        .map(|field| format!("{}{}={}", star(field.secret), field.label, *field.text))
        .collect()
}

/// What a person reads before anything is stored.
fn notes(brought: &Brought) -> Vec<String> {
    let notes = brought.notes().into_iter();
    notes
        .map(|note| format!("{}: {}", note.title, note.text))
        .collect()
}

fn told<'a>(brought: &'a Brought, name: &str) -> Vec<&'a str> {
    let told = brought.told.iter().filter(|told| told.name == name);
    told.map(|told| &*told.what).collect()
}

/// An archive with one compressed file and one that is not.
fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut out, mut list) = (Vec::new(), Vec::new());
    for (at, (name, text)) in files.iter().enumerate() {
        let packed = match at % 2 {
            0 => miniz_oxide::deflate::compress_to_vec(text, 6),
            _ => text.to_vec(),
        };
        let method: u16 = if at % 2 == 0 { 8 } else { 0 };
        let start = u32::try_from(out.len()).unwrap();
        let sizes = [packed.len(), text.len()].map(|n| u32::try_from(n).unwrap().to_le_bytes());
        let length = u16::try_from(name.len()).unwrap().to_le_bytes();
        let middle = [
            &[20, 0, 0, 0][..],
            &method.to_le_bytes(),
            &[0; 8],
            &sizes[0],
            &sizes[1],
            &length,
            &[0, 0],
        ]
        .concat();
        out.extend([&b"PK\x03\x04"[..], &middle, name.as_bytes(), &packed].concat());
        list.extend(
            [
                &b"PK\x01\x02\x14\x00"[..],
                &middle,
                &[0; 10],
                &start.to_le_bytes(),
                name.as_bytes(),
            ]
            .concat(),
        );
    }
    let count = u16::try_from(files.len()).unwrap().to_le_bytes();
    let (size, at) = (
        u32::try_from(list.len()).unwrap(),
        u32::try_from(out.len()).unwrap(),
    );
    out.extend(&list);
    out.extend(
        [
            &b"PK\x05\x06\0\0\0\0"[..],
            &count,
            &count,
            &size.to_le_bytes(),
            &at.to_le_bytes(),
            &[0, 0],
        ]
        .concat(),
    );
    out
}

#[test]
fn bitwarden_comes_along_whole() {
    let all = brought(BITWARDEN.as_bytes());
    assert_eq!(all.from, "Bitwarden or Vaultwarden");
    assert_eq!(
        login(&all, "Home router"),
        [
            "Home router",
            "admin",
            "https://router.example",
            "On\ntwo lines",
            "made-Up-1!"
        ]
    );
    let item = find(&all, "Home router");
    assert_eq!(
        (item.folder.as_deref(), item.favorite),
        (Some("Home"), true)
    );
    assert_eq!(
        own(&all, "Home router"),
        [
            "Other website=https://192.0.2.1",
            "*WPS PIN=0000",
            "Floor=2"
        ]
    );
    // Only the code stays beside it.
    assert_eq!(
        fields(&all, "Home router, more", Kind::Other),
        ["*totp=otpauth://totp/made-up?secret=JBSWY3DPEHPK3PXP"]
    );
    assert_eq!(
        told(&all, "Home router").len(),
        2,
        "the passkey, and what is beside it"
    );
    assert_eq!(fields(&all, "A plan", Kind::Note), ["*text=Dig a pond."]);
    assert_eq!(
        fields(&all, "Family card", Kind::Card),
        [
            "holder=Ada Example",
            "*number=4111111111111111",
            "expires=2027-04",
            "*code=000",
            "brand=Visa"
        ]
    );
    let ada = fields(&all, "Ada", Kind::Person);
    assert!(
        ada.contains(&"street=1 Made-up Street\nFloor 2".into()),
        "{ada:?}"
    );
    assert!(
        ada.contains(&"*social-security-number=000-00-0000".into()),
        "{ada:?}"
    );
    assert_eq!(
        fields(&all, "Shop", Kind::SshKey),
        ["*private=made-up private", "public=made-up public"]
    );
    // Without a password it is no login of Vault, and still it is there.
    assert_eq!(fields(&all, "Only a name", Kind::Other), ["login=ada"]);
    assert_eq!(all.items.len(), 7);
    assert_eq!(told(&all, "The trash"), ["1 in the trash were left there."]);
    assert_eq!(
        told(&all, "Earlier passwords"),
        ["1 that were replaced long ago were left out."]
    );
}

#[test]
fn onepassword_comes_along_whole() {
    let file = zip(&[
        ("export.attributes", b"{}"),
        ("files/made-up.pdf", b"made up"),
        ("export.data", ONEPASSWORD.as_bytes()),
    ]);
    let all = brought(&file);
    assert_eq!(all.from, "1Password");
    assert_eq!(
        login(&all, "Mail"),
        [
            "Mail",
            "ada@mail.example",
            "https://mail.example",
            "A note.",
            "made-Up-2!"
        ]
    );
    assert_eq!(
        own(&all, "Mail"),
        [
            "Other website=https://webmail.example",
            "*First pet=Rex",
            "Tags=daily, home"
        ]
    );
    assert_eq!(
        fields(&all, "Mail, more", Kind::Other),
        ["*totp=otpauth://totp/made-up?secret=JBSWY3DPEHPK3PXP"]
    );
    assert_eq!(find(&all, "Mail").folder.as_deref(), Some("Private"));
    assert!(find(&all, "Mail").favorite);
    assert_eq!(login(&all, "Old password")[4], "made-Up-3!");
    assert_eq!(
        fields(&all, "Family card", Kind::Card),
        [
            "holder=Ada Example",
            "type=visa",
            "*number=4111111111111111",
            "*code=000",
            "expires=2027-04"
        ]
    );
    assert_eq!(
        fields(&all, "Passport", Kind::Document),
        ["type=Passport", "*number=X0000000", "expires=2027-04-23"]
    );
    assert_eq!(
        fields(&all, "Home network", Kind::Wifi),
        ["network=Home", "*password=made-Up-4!"]
    );
    assert_eq!(
        fields(&all, "Shop", Kind::SshKey),
        ["*private=made-up private", "public=ssh-ed25519 made-up"]
    );
    assert!(fields(&all, "Ada", Kind::Person).contains(&"city=Exampletown".into()));
    assert_eq!(all.items.len(), 8);
    assert!(told(&all, "Attached files")[0].contains("so 1 stay"));
}

#[test]
fn proton_pass_comes_along_whole() {
    let plain = brought(PROTON.as_bytes());
    let packed = zip(&[("Proton Pass/data.json", PROTON.as_bytes())]);
    for all in [plain, brought(&packed)] {
        assert_eq!(all.from, "Proton Pass");
        assert_eq!(
            login(&all, "Forum"),
            ["Forum", "ada", "https://forum.example", "", "made-Up-5!"]
        );
        assert_eq!(login(&all, "Old forum")[1], "old-ada");
        assert_eq!(
            own(&all, "Forum"),
            ["Email=ada@mail.example", "*Backup code=0000"]
        );
        assert!(fields(&all, "Family card", Kind::Card).contains(&"expires=2027-04".into()));
        assert_eq!(
            fields(&all, "Shopping", Kind::Other),
            ["email-alias=shop@alias.example"]
        );
        assert_eq!(told(&all, "The trash").len(), 1);
        assert_eq!(all.items.len(), 5);
    }
}

#[test]
fn csv_files_of_many_products() {
    let secret = "made-Up,\"6\"!";
    let quoted = "\"made-Up,\"\"6\"\"!\"";
    for (from, text) in [
        (
            "Bitwarden or Vaultwarden",
            format!(
                "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\nHome,1,login,Router,A note,,0,https://router.example,admin,{quoted},"
            ),
        ),
        (
            "1Password",
            format!(
                "Title,Url,Username,Password,OTPAuth,Favorite,Archived,Tags,Notes\nRouter,https://router.example,admin,{quoted},,true,false,,A note"
            ),
        ),
        (
            "Proton Pass",
            format!(
                "type,name,url,email,username,password,note,totp,createTime,modifyTime,vault\nlogin,Router,https://router.example,,admin,{quoted},A note,,1,2,Home"
            ),
        ),
        (
            "LastPass",
            format!(
                "url,username,password,totp,extra,name,grouping,fav\nhttps://router.example,admin,{quoted},,A note,Router,Home,1"
            ),
        ),
        (
            "Apple Passwords",
            format!(
                "Title,URL,Username,Password,Notes,OTPAuth\nRouter,https://router.example,admin,{quoted},A note,"
            ),
        ),
        (
            "Chrome or a browser like it",
            format!(
                "name,url,username,password,note\nRouter,https://router.example,admin,{quoted},A note"
            ),
        ),
        (
            "KeePassXC",
            format!(
                "\"Group\",\"Title\",\"Username\",\"Password\",\"URL\",\"Notes\",\"TOTP\",\"Icon\",\"Last Modified\",\"Created\"\n\"Home\",\"Router\",\"admin\",{quoted},\"https://router.example\",\"A note\",\"\",\"0\",\"\",\"\""
            ),
        ),
        (
            "A CSV file",
            format!(
                "\u{feff}Title;User name;Password;Website;Comment\r\nRouter;admin;{quoted};https://router.example;A note\r\n"
            ),
        ),
    ] {
        let all = brought(text.as_bytes());
        assert_eq!(all.from, from);
        assert_eq!(
            login(&all, "Router"),
            [
                "Router",
                "admin",
                "https://router.example",
                "A note",
                secret
            ],
            "{from}"
        );
        // Bitwarden, 1Password and LastPass know favorites.
        assert_eq!(
            find(&all, "Router").favorite,
            matches!(from, "Bitwarden or Vaultwarden" | "1Password" | "LastPass")
        );
        let more = all.items.iter().filter(|item| item.name != "Router");
        assert!(more.clone().count() <= 1, "{from}");
    }
}

#[test]
fn a_table_without_names_uses_the_website() {
    let text = "\"url\",\"username\",\"password\",\"httpRealm\",\"formActionOrigin\",\"guid\",\"timeCreated\",\"timeLastUsed\",\"timePasswordChanged\"\n\"https://www.forum.example\",\"ada\",\"made-Up-7!\",\"\",\"https://forum.example\",\"{1}\",\"1\",\"1\",\"1\"";
    let all = brought(text.as_bytes());
    assert_eq!((all.from, all.items.len()), ("Firefox", 1));
    assert_eq!(login(&all, "forum.example")[1], "ada");
}

#[test]
fn a_note_of_lastpass_is_a_note() {
    let text = "url,username,password,totp,extra,name,grouping,fav\nhttp://sn,,,,\"Dig a pond.\",A plan,,0";
    let all = brought(text.as_bytes());
    assert_eq!(fields(&all, "A plan", Kind::Note), ["*text=Dig a pond."]);
}

#[test]
fn columns_that_nobody_knows_come_along_covered() {
    let text =
        "title,password,Door code,\u{41a}\u{43e}\u{434}\nCellar,made-Up-8!,0000,1111\nshort,x";
    let all = brought(text.as_bytes());
    assert_eq!(
        own(&all, "Cellar"),
        ["*Door code=0000", "*\u{41a}\u{43e}\u{434}=1111"]
    );
    assert_eq!(told(&all, "short").len(), 1, "its line is not complete");
}

#[test]
fn nothing_is_left_out_without_a_word() {
    let many: String = (0..40).map(|n| format!(",\"f{n}\"")).collect();
    let cells: String = (0..40).map(|n| format!(",v{n}")).collect();
    let text = format!("title,password{many}\nMany,made-Up-9!{cells}");
    let all = brought(text.as_bytes());
    // The login takes as many as it can hold, and the others lie beside it.
    let own = own(&all, "Many");
    assert_eq!((own.len(), &*own[29]), (30, "*f29=v29"));
    let more = fields(&all, "Many, more", Kind::Other);
    assert_eq!(more.len(), 10);
    assert_eq!((&*more[0], &*more[9]), ("*f30=v30", "*f39=v39"));

    let text = "title,username,password,note\nHidden,a\u{200b}da,made-Up,x\nEmoji,ada,made-Up,\u{1f468}\u{200d}\u{1f469}\nSpace,ada,\" made up \",";
    let all = brought(text.as_bytes());
    assert_eq!(
        told(&all, "Hidden"),
        ["Its user name has a sign that nobody can see."]
    );
    assert_eq!(
        told(&all, "Emoji"),
        ["Signs that nobody can see were taken out of its text."]
    );
    assert_eq!(
        login(&all, "Space")[4],
        " made up ",
        "a password is never changed"
    );
    assert_eq!(all.items.len(), 2);
    let all = brought("title,password\nCode,made\u{200b}up".as_bytes());
    assert_eq!(
        told(&all, "Code"),
        ["Its password has a sign that nobody can see."]
    );
    assert!(
        all.items.is_empty(),
        "it would open nothing without that sign"
    );
    for told in &all.told {
        assert!(!told.what.contains("made"), "no secret is repeated");
    }
}

#[test]
fn a_whole_file_is_told_in_a_few_lines() {
    assert_eq!(
        notes(&brought(BITWARDEN.as_bytes())),
        [
            "1 passkey cannot come along: Home router. Make a new one on its website.",
            "1 has more than a login of Vault holds: One-time codes, and what does not fit into it, are kept beside it, covered.",
            "1 in the trash stays there: You threw it away before.",
            "1 earlier password stays there: It was replaced before.",
        ]
    );
    let text =
        "title,username,password\nLost,a\u{200b}da,made-Up\nShort,ada\nTiny,bob\nWhole,ada,made-Up";
    assert_eq!(
        notes(&brought(text.as_bytes())),
        [
            "Lost is not brought along: Its user name has a sign that nobody can see.",
            "2 lines do not fit the first one: Short and Tiny. Compare with the original.",
        ]
    );
    // However many are lost, none of them is lost without a word.
    let lines: String = (0..60).map(|n| format!("\nL{n},made\u{200b}up")).collect();
    let many = brought(format!("title,password{lines}").as_bytes()).notes();
    assert_eq!(many.len(), 51);
    assert_eq!(many[50].title, "10 were not brought along");
    assert_eq!(
        many[50].text,
        "L50, L51, L52, L53, L54, L55, L56, L57, L58 and L59."
    );
}

/// Gives a little at a time, as a file from another app can.
struct Slowly<'a>(&'a [u8]);

impl std::io::Read for Slowly<'_> {
    fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
        let most = to.len().min(7_001);
        self.0.read(&mut to[..most])
    }
}

#[test]
fn a_file_is_loaded_whole_or_not_at_all() {
    for length in [0, 1, 64 * 1024, 64 * 1024 + 1, 300_000] {
        let file: Vec<u8> = (0..length).map(|n: usize| (n % 251) as u8).collect();
        assert_eq!(*load(Slowly(&file)).unwrap(), file);
    }
    // A folder opens like a file, and then cannot be read.
    let folder = std::fs::File::open(".").unwrap();
    assert_eq!(load(folder).unwrap_err(), Problem::Unread);
}

#[test]
fn what_cannot_be_read_says_why() {
    for (file, why) in [
        (&b""[..], Problem::Unknown),
        (b"just some words", Problem::Unknown),
        (b"[1, 2]", Problem::Unknown),
        (b"{\"made\": \"up\"}", Problem::Unknown),
        (b"\xff\xfe\x00", Problem::Unknown),
        (b"one,two\nthree,four", Problem::Unknown),
        (b"{\"encrypted\": true, \"data\": \"x\"}", Problem::Sealed),
        (b"-----BEGIN PGP MESSAGE-----", Problem::Sealed),
        (b"\x03\xd9\xa2\x9a\x67\xfb\x4b\xb5", Problem::KeePass),
        (
            b"<?xml version=\"1.0\"?><KeePassFile></KeePassFile>",
            Problem::KeePass,
        ),
        (b"{\"items\": [", Problem::Damaged),
        (b"title,password\n\"cut off", Problem::Damaged),
        (b"PK\x03\x04 and nothing", Problem::Damaged),
    ] {
        assert_eq!(refused(file), why, "{}", String::from_utf8_lossy(file));
        assert!(!why.explain().is_empty());
    }
    assert_eq!(
        refused(&zip(&[("Proton Pass/data.pgp", b"x")])),
        Problem::Sealed
    );
    assert_eq!(refused(&zip(&[("holiday.jpg", b"x")])), Problem::Unknown);
}

#[test]
fn a_damaged_archive_harms_nothing() {
    let file = zip(&[("export.data", ONEPASSWORD.as_bytes())]);
    for end in (0..file.len()).step_by(37) {
        assert!(read(&file[..end], NOW).is_err(), "cut off at {end}");
    }
    for at in 0..file.len() {
        let mut damaged = file.clone();
        damaged[at] ^= 0x55;
        let _ = read(&damaged, NOW); // whatever it says, it comes back
    }
    // A size that promises more than there may be.
    let list = file
        .windows(4)
        .rposition(|part| part == b"PK\x01\x02")
        .unwrap();
    let mut huge = file.clone();
    huge[list + 24..list + 28].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(refused(&huge), Problem::TooBig);
    // One that says less than is in it is not unpacked to the end.
    let mut small = file;
    small[list + 24..list + 28].copy_from_slice(&10_u32.to_le_bytes());
    assert_eq!(refused(&small), Problem::Damaged);
}

#[test]
fn what_does_not_fit_into_a_login_lies_beside_it() {
    let long = "x".repeat(2_001);
    let name = "n".repeat(101);
    let text = format!(
        "title,password,PIN,pin,Long,{name},Lines,Tab,otp link\nA,made-Up,1,2,{long},3,\"a\nb\",a\tb,otpauth://totp/a?secret=JBSWY3DPEHPK3PXP"
    );
    let all = brought(text.as_bytes());
    // Two names that differ in capital letters only would be one for a person.
    assert_eq!(own(&all, "A"), ["*PIN=1", "*pin 2=2", "*Lines=a\nb"]);
    let more = fields(&all, "A, more", Kind::Other);
    assert_eq!(more.len(), 4, "{more:?}");
    assert!(more[0].starts_with("*long=xxx") && more[1].ends_with("n=3"));
    assert!(more[2] == "*tab=a\tb" && more[3].starts_with("*otp-link=otpauth"));

    // A name in another script stays with its text where only labels fit.
    let text = "title,login,password,\u{41a}\u{43e}\u{434}\nB,ada,,1111";
    let all = brought(text.as_bytes());
    let fields = fields(&all, "B", Kind::Other);
    assert_eq!(fields, ["login=ada", "*field=\u{41a}\u{43e}\u{434}: 1111"]);
}
