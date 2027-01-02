// SPDX-License-Identifier: GPL-3.0-only
//! Uses the real program as a person does, and as an assistant does. Made-up
//! data only.

use gc_vault::wire::{Link, Reply, Request, Wish};
use goreecloud_vault_app::vault::Secret;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

const PHRASE: &str = "made-up words for a test";
const PROGRAM: &str = env!("CARGO_BIN_EXE_gc-vault");

/// A home and a folder in memory of its own.
struct Desk(PathBuf);

struct Said {
    good: bool,
    out: String,
    err: String,
}

impl Said {
    fn good(self) -> String {
        assert!(self.good, "{}{}", self.out, self.err);
        self.out
    }

    fn bad(self) -> String {
        assert!(!self.good, "it worked: {}", self.out);
        self.err
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = self.say("lock", "");
        // The keeper ends by itself. Its folder goes away under it.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Desk {
    fn new() -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        // Short, because the path of a socket has to be.
        let path = std::env::temp_dir().join(format!("gcv-{}-{number}", std::process::id()));
        for folder in ["", "data", "run", "shop"] {
            std::fs::create_dir_all(path.join(folder)).unwrap();
        }
        let private = std::fs::Permissions::from_mode(0o700);
        std::fs::set_permissions(path.join("run"), private).unwrap();
        Self(path)
    }

    fn ready() -> Self {
        let desk = Self::new();
        desk.set_up(&["setup"], PHRASE);
        desk.say("unlock --stdin", PHRASE).good();
        desk
    }

    fn dress(&self, command: &mut Command) {
        command
            .env("HOME", &self.0)
            .env("XDG_DATA_HOME", self.0.join("data"))
            .env("XDG_RUNTIME_DIR", self.0.join("run"))
            .current_dir(self.0.join("shop"));
    }

    fn command(&self, program: &str, words: &[&str]) -> Command {
        let mut command = Command::new(program);
        self.dress(&mut command);
        command.args(words);
        command
    }

    fn all(&self, mut command: Command, typed: &str) -> Said {
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().unwrap();
        let _ = child.stdin.take().unwrap().write_all(typed.as_bytes());
        let done = child.wait_with_output().unwrap();
        Said {
            good: done.status.success(),
            out: String::from_utf8(done.stdout).unwrap(),
            err: String::from_utf8(done.stderr).unwrap(),
        }
    }

    fn words(&self, words: &[&str], typed: &str) -> Said {
        self.all(self.command(PROGRAM, words), typed)
    }

    /// Words without spaces in them.
    fn say(&self, words: &str, typed: &str) -> Said {
        self.words(&words.split(' ').collect::<Vec<_>>(), typed)
    }

    /// The same, from another terminal.
    fn elsewhere(&self, words: &str, typed: &str) -> Said {
        let words: Vec<_> = ["-w", PROGRAM]
            .into_iter()
            .chain(words.split(' '))
            .collect();
        self.all(self.command("setsid", &words), typed)
    }

    /// Type the recovery key back from what the program showed.
    fn set_up(&self, words: &[&str], phrase: &str) -> String {
        let mut command = self.command(PROGRAM, words);
        command
            .arg("--stdin")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        let mut child = command.stderr(Stdio::null()).spawn().unwrap();
        let mut typed = child.stdin.take().unwrap();
        writeln!(typed, "{phrase}").unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let key = lines.find_map(|line| {
            let line = line.unwrap();
            (line.matches('-').count() == 7).then(|| line.trim().to_owned())
        });
        let key = key.unwrap();
        writeln!(typed, "{key}").unwrap();
        lines.for_each(drop);
        assert!(child.wait().unwrap().success());
        key
    }

    fn get(&self, name: &str) -> String {
        let said = self.words(&["get", name, "--stdin"], PHRASE).good();
        said.trim_end_matches('\n').to_owned()
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.0.join("shop").join(name), text).unwrap();
    }

    fn socket(&self) -> PathBuf {
        self.0.join("run/gc-vault/socket")
    }

    fn keeper(&self) -> u32 {
        let stream = std::os::unix::net::UnixStream::connect(self.socket()).unwrap();
        let peer = rustix::net::sockopt::socket_peercred(&stream).unwrap();
        peer.pid.as_raw_nonzero().get().unsigned_abs()
    }

    fn folders_for_programs(&self) -> usize {
        let entries = std::fs::read_dir(self.0.join("run/gc-vault")).unwrap();
        let names = entries.map(|entry| entry.unwrap().file_name());
        names
            .filter(|name| name.as_encoded_bytes().starts_with(b"run-"))
            .count()
    }
}

fn soon(what: &str, mut is: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(40);
    while !is() {
        assert!(Instant::now() < end, "it did not happen: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_whole_day() {
    let desk = Desk::new();
    assert!(desk.say("list", "").bad().contains("gc-vault unlock"));
    assert!(
        desk.say("unlock --stdin", PHRASE)
            .bad()
            .contains("gc-vault setup")
    );
    assert!(!desk.0.join("data/goreecloud-vault-preview").exists());
    assert!(
        desk.say("setup --stdin", "short")
            .bad()
            .contains("at least 15")
    );
    desk.set_up(&["setup"], PHRASE);
    assert!(desk.say("setup --stdin", PHRASE).bad().contains("already"));
    let why = desk.say("unlock --stdin", "quite different words").bad();
    assert_eq!(why, "That passphrase does not open the vault.\n");
    assert!(
        desk.say("unlock --stdin", PHRASE)
            .good()
            .contains("15 minutes")
    );
    assert!(
        desk.say("status", "")
            .good()
            .contains("me: open in this terminal")
    );

    let words = [
        "add",
        "password",
        "home-router",
        "--title",
        "Home router",
        "--login",
        "admin",
    ];
    desk.words(&words, "").good();
    let made = desk.get("home-router");
    assert_eq!(made.len(), 20);
    assert_eq!(desk.get("home-router.login"), "admin");
    desk.say("add password plain --length 30 --no-symbols", "")
        .good();
    let plain = desk.get("plain.password");
    assert!(plain.len() == 30 && plain.bytes().all(|b| b.is_ascii_alphanumeric()));
    desk.say("add token payment --site pay.example", "").good();
    assert_eq!(desk.get("payment").len(), 44);
    desk.say("add token own --type --stdin", "made-up-token")
        .good();
    assert_eq!(desk.get("own"), "made-up-token");
    desk.say("add note plan", "One.\n\nTwo.\n").good();
    assert_eq!(desk.get("plan"), "One.\n\nTwo.");
    let public = desk.say("add ssh-key deploy --comment shop", "").good();
    assert!(public.contains("\nssh-ed25519 AAAA") && public.trim_end().ends_with(" shop"));
    assert!(
        desk.get("deploy")
            .starts_with("-----BEGIN OPENSSH PRIVATE KEY-----")
    );
    desk.say("add other shop-database", "").good();
    desk.say("set shop-database.user --open --stdin", "shop")
        .good();
    desk.say("set shop-database.password --make", "").good();
    assert_eq!(desk.get("shop-database.user"), "shop");
    // With one secret in it, that one is meant.
    assert_eq!(
        desk.get("shop-database"),
        desk.get("shop-database.password")
    );

    let list = desk.say("list", "").good();
    assert_eq!(list.lines().count(), 7, "{list}");
    assert!(
        list.contains("home-router    password  Home router"),
        "{list}"
    );
    assert_eq!(desk.say("list ROUTER", "").good().lines().count(), 1);
    let show = desk.say("show home-router", "").good();
    assert!(show.contains("login: admin") && show.contains("password: secret"));
    let private = [&made, &plain, "made-up-token", "Two."];
    let all = [
        list,
        show,
        desk.say("show own", "").good(),
        desk.say("show plan", "").good(),
    ];
    let all = all.concat() + &desk.say("history", "").good();
    assert!(private.iter().all(|secret| !all.contains(*secret)), "{all}");

    desk.words(&["set", "home-router", "--title", "Router"], "")
        .good();
    desk.say("set home-router.password --stdin", "made-up-2")
        .good();
    assert_eq!(desk.get("home-router"), "made-up-2");
    // A secret cannot be made open afterwards.
    // What was a secret once stays one, whatever is said later.
    desk.say("add token door", "").good();
    desk.say("set door.token --open --stdin", "made-up-door")
        .good();
    assert!(!desk.say("show door", "").good().contains("made-up-door"));
    assert_eq!(desk.get("door"), "made-up-door");
    desk.say("remove door --yes", "").good();
    desk.say("set home-router.password --open --stdin", "made-up-3")
        .good();
    assert!(
        desk.say("show home-router", "")
            .good()
            .contains("password: secret")
    );
    assert!(
        desk.say("set home-router.front-door --stdin", "0042")
            .good()
            .contains("home-router.front-door is saved")
    );
    let shown = desk.say("show home-router", "").good();
    assert!(
        shown.contains("front-door: secret") && !shown.contains("0042"),
        "{shown}"
    );
    assert_eq!(
        desk.say("get home-router.front-door --stdin", PHRASE)
            .good(),
        "0042\n"
    );
    assert!(
        desk.say("remove home-router --stdin", "n")
            .bad()
            .contains("Nothing was done")
    );
    desk.say("remove home-router --stdin", "y").good();
    assert!(
        desk.say("show home-router", "")
            .bad()
            .contains("was removed")
    );
    let why = desk.say("add password home-router", "").bad();
    assert!(why.contains("never given twice"), "{why}");
    desk.say("remove shop-database.user --yes", "").good();
    assert!(!desk.say("show shop-database", "").good().contains("user"));

    for words in [
        "get plain --stdin",
        "see",
        "list --open",
        "add password",
        "add password A",
        "add password a --nothing",
        "unlock --minutes soon",
    ] {
        desk.say(words, "wrong words, quite wrong").bad();
    }
    desk.say("lock", "").good();
    assert!(desk.say("list", "").bad().contains("locked"));
    desk.say("unlock --stdin", PHRASE).good();
    assert_eq!(desk.say("list", "").good().lines().count(), 6);
}

#[test]
fn every_kind_has_fields_of_its_own() {
    let desk = Desk::ready();
    assert_eq!(desk.say("kinds", "").good().lines().count(), 21);
    let card = desk.say("kinds card", "").good();
    assert!(
        card.contains("number           Card number  secret"),
        "{card}"
    );
    assert!(
        desk.say("kinds boat", "")
            .bad()
            .contains("does not know boat")
    );
    assert!(desk.say("add boat x", "").bad().contains("gc-vault kinds"));

    // One line for each field that was not given, in the order of `kinds card`.
    let words = [
        "add",
        "card",
        "visa",
        "--title",
        "Family card",
        "--stdin",
        "--with",
    ];
    let typed = "4111 1111 1111 1112\n2029-13\n123\n\nMade-up Bank\n\n\n";
    let said = desk.words(&[&words[..], &["holder=Ada Example"]].concat(), typed);
    let said = said.good();
    assert!(said.contains("The card visa is saved."), "{said}");
    assert!(said.contains("Look again: number has a digit"), "{said}");
    assert!(
        said.contains("expires is not a month like 2026-12"),
        "{said}"
    );
    assert!(!said.contains("1112"), "{said}");
    desk.say("set visa.expires --open --stdin", "2029-12")
        .good();
    let said = desk.say("set visa.number --open --stdin", "4111 1111 1111 1111");
    assert_eq!(said.good(), "visa.number is saved.\n");
    let show = desk.say("show visa", "").good();
    for line in [
        "Family card (card)",
        "holder: Ada Example",
        "number: secret, ends with 1111",
        "code: secret",
        "expires: 2029-12",
        "bank: Made-up Bank",
    ] {
        assert!(show.lines().any(|found| found == line), "{line}: {show}");
    }
    assert!(!show.contains("4111") && !show.contains("123"), "{show}");
    assert!(
        !show.contains("pin") && !show.contains("vault-kind"),
        "{show}"
    );
    assert_eq!(desk.get("visa"), "4111 1111 1111 1111");
    let refused = desk.say("add card b --stdin --with number=1", "").bad();
    assert!(refused.contains("never a word of a command"), "{refused}");
    desk.say("add card b --stdin --with boat=1", "").bad();
    desk.say("add card b --stdin --login ada", "").bad();
    desk.say("add token b --with site=x", "").bad();

    // Vault makes the password of a network. Its kind has no number in a chamber.
    let typed = "Home\n\nWPA3 only\n\n\n\n\n";
    desk.say("add wifi home --stdin", typed).good();
    let made = desk.get("home");
    assert!(made.len() == 20 && made.bytes().all(|b| b.is_ascii_alphanumeric()));
    desk.say("set home.hidden --open --stdin", "Yes").good();
    let show = desk.say("show home", "").good();
    assert!(
        show.contains("home (Wi-Fi)") && show.contains("hidden: Yes"),
        "{show}"
    );
    assert!(show.contains("password: secret") && !show.contains("vault-kind"));
    desk.say("set home.vault-kind --stdin", "card").bad();
    let said = desk.say("set home.password --stdin", "short").good();
    assert!(said.contains("not one that a network accepts"), "{said}");
    let list = desk.say("list", "").good();
    assert!(list.contains("visa  card      Family card"), "{list}");

    // An assistant learns that there is a card, and nothing that is on it.
    let mut helper = Assistant::start(&desk);
    let list = helper.tool("vault_list", json!({})).unwrap();
    for private in ["Ada", "1111", "2029", "Made-up Bank"] {
        assert!(!list.contains(private), "{private}: {list}");
    }
    let seen: Value = serde_json::from_str(&list).unwrap();
    assert_eq!(seen["items"][0]["kind"], "card");
    assert_eq!(seen["items"][0]["fields"], json!({}));
    assert_eq!(seen["items"][1]["fields"]["network"], "Home");
    let guests = json!({"kind": "wifi", "name": "guests", "fields": {"network": "Guests"}});
    helper.tool("vault_make", guests).unwrap();
    assert_eq!(desk.get("guests").len(), 20);
    let server = json!({"kind": "server", "name": "shop", "fields": {"password": "made-up"}});
    helper.tool("vault_make", server).unwrap();
    assert!(
        desk.say("show shop", "")
            .good()
            .contains("password: secret")
    );
    let ada = json!({"kind": "person", "name": "ada", "fields": {"city": "Made-up Town"}});
    helper.tool("vault_make", ada).unwrap();
    assert!(
        !helper
            .tool("vault_list", json!({}))
            .unwrap()
            .contains("Town")
    );
    assert!(
        desk.say("show ada", "")
            .good()
            .contains("city: Made-up Town")
    );
}

#[test]
fn another_terminal_has_to_prove_itself() {
    let desk = Desk::ready();
    desk.say("add password shop", "").good();
    for words in [
        "list",
        "show shop",
        "add note x",
        "remove shop --yes",
        "run --set A=shop -- env",
        "get shop --stdin",
    ] {
        let why = desk.elsewhere(words, PHRASE).bad();
        assert!(why.contains("another terminal"), "{words}: {why}");
    }
    assert!(
        desk.elsewhere("unlock --stdin", "wrong words, quite wrong")
            .bad()
            .contains("does not open")
    );
    assert!(
        desk.elsewhere("status", "")
            .good()
            .contains("in another terminal")
    );
    // Locking takes nothing from anybody.
    desk.elsewhere("lock", "").good();
    assert!(desk.say("list", "").bad().contains("locked"));
}

#[test]
fn the_keeper_keeps_to_itself() {
    let desk = Desk::ready();
    let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&desk.socket()), 0o600);
    assert_eq!(mode(&desk.0.join("run/gc-vault")), 0o700);
    let keeper = desk.keeper();
    for file in ["mem", "environ", "maps"] {
        let read = std::fs::File::open(format!("/proc/{keeper}/{file}"));
        assert!(read.is_err(), "{file} can be read");
    }
    // Whoever opens the folder for others gets nothing from it.
    std::fs::set_permissions(
        desk.0.join("run/gc-vault"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    assert!(desk.say("list", "").bad().contains("not private"));
    std::fs::set_permissions(
        desk.0.join("run/gc-vault"),
        std::fs::Permissions::from_mode(0o700),
    )
    .unwrap();
    desk.say("lock", "").good();
    let keeper = format!("/proc/{keeper}");
    soon("the keeper ends", || !Path::new(&keeper).exists());
}

#[test]
fn a_program_gets_what_the_project_names() {
    let desk = Desk::ready();
    desk.say("add token shop --type --stdin", "made-up \"$x\"")
        .good();
    desk.say("add password db --login shopper", "").good();
    desk.say("add ssh-key deploy", "").good();
    let password = desk.get("db");
    desk.write("vault.env", "# Names only\nTOKEN = shop\nDB_USER=vault://me/db.login\nDB = db\nPORT = \"8080\"\nKEY = @deploy\n");
    let print = "printf '%s\\n' \"$TOKEN\" \"$DB_USER\" \"$DB\" \"$PORT\"; head -1 \"$KEY\"; stat -c %a \"$KEY\"";
    let run = ["run", "--stdin", "--", "sh", "-c", print];
    assert!(desk.words(&run, "n").bad().contains("Nothing was done"));
    let said = desk.words(&run, "y");
    let asked = said.err.clone();
    for part in [
        "sh would get from vault.env",
        "shop as TOKEN",
        "vault://me/db.login as DB_USER",
        "deploy as a file, in KEY",
    ] {
        assert!(asked.contains(part), "{asked}");
    }
    let expected = format!(
        "made-up \"$x\"\nshopper\n{password}\n8080\n-----BEGIN OPENSSH PRIVATE KEY-----\n600\n"
    );
    assert_eq!(said.good(), expected);
    soon("the file is gone", || desk.folders_for_programs() == 0);

    // Nothing starts if anything is missing, and everything missing is named.
    desk.write("other.env", "A = nothing\nB = db.pin\nC = db");
    let why = desk
        .say("run --yes --file other.env -- touch started", "")
        .bad();
    assert!(
        why.contains("nothing called nothing") && why.contains("no field called pin"),
        "{why}"
    );
    assert!(!desk.0.join("shop/started").exists());
    desk.write("bad.env", "PATH = \"/tmp\"");
    assert!(
        desk.say("run --yes --file bad.env -- true", "")
            .bad()
            .contains("bad.env, Line 1")
    );

    // Without a file of a project there is nothing to agree to.
    let said = desk.say("run --set T=shop -- printenv T", "").good();
    assert_eq!(said, "made-up \"$x\"\n");
    assert!(
        desk.say("run --set T=made-up$ -- true", "")
            .bad()
            .contains("never the secret")
    );

    desk.write(
        "compose.yaml",
        "db:\n  password: vault://me/shop\n  user: \"vault://me/db.login\"\n",
    );
    let said = desk
        .say("run --yes --fill compose.yaml -- cat compose.yaml", "")
        .good();
    assert_eq!(
        said,
        "db:\n  password: \"made-up \\\"$x\\\"\"\n  user: \"shopper\"\n"
    );
    // How the program ends is how the command ends.
    let mut ended = desk.command(
        PROGRAM,
        &["run", "--set", "T=shop", "--", "sh", "-c", "exit 7"],
    );
    assert_eq!(ended.status().unwrap().code(), Some(7));

    desk.say("lock", "").good();
    desk.words(&run, "y").bad();
}

#[test]
fn ssh_signs_without_getting_the_key() {
    let desk = Desk::ready();
    let public = desk.say("add ssh-key deploy --comment shop", "").good();
    desk.say("add ssh-key other", "").good();
    let public = public
        .lines()
        .find(|line| line.starts_with("ssh-"))
        .unwrap();
    desk.write("key.pub", public);
    desk.write("letter", "made up");
    desk.write("signers", &format!("me@example {public}"));
    let sign = "ssh-add -L && ssh-keygen -q -Y sign -f key.pub -n test letter && ssh-keygen -Y verify -f signers -I me@example -n test -s letter.sig < letter; ssh-add -D";
    let said = desk.words(&["run", "--ssh", "deploy", "--", "sh", "-c", sign], "");
    assert!(!said.good, "a program cannot take the keys away");
    assert!(
        said.out
            .starts_with(&format!("{public}\nGood \"test\" signature")),
        "{}{}",
        said.out,
        said.err
    );
    soon("the socket is gone", || desk.folders_for_programs() == 0);
    assert!(
        desk.say("run --ssh nothing -- true", "")
            .bad()
            .contains("nothing called")
    );

    // Locking takes the key away from a program that still runs.
    let mut program = desk.command(
        PROGRAM,
        &[
            "run",
            "--ssh",
            "deploy",
            "--",
            "sh",
            "-c",
            "read x; ssh-add -L",
        ],
    );
    let mut program = program
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    soon("the socket is there", || desk.folders_for_programs() == 1);
    desk.say("lock", "").good();
    writeln!(program.stdin.take().unwrap()).unwrap();
    let done = program.wait_with_output().unwrap();
    assert!(!done.status.success() && done.stdout.is_empty());
}

#[test]
fn users_have_vaults_of_their_own() {
    let desk = Desk::ready();
    let other = "words that anna made up";
    assert_eq!(desk.say("user list", "").good(), "me  (you)\n");
    for name in ["Anna", "me", "../x"] {
        desk.words(&["user", "add", name, "--stdin"], other).bad();
    }
    desk.set_up(&["user", "add", "anna"], other);
    assert_eq!(desk.say("user list", "").good(), "me  (you)\nanna\n");
    assert!(
        desk.say("unlock --user anna --stdin", PHRASE)
            .bad()
            .contains("does not open")
    );
    desk.say("unlock --user anna --stdin", other).good();
    desk.say("add token shop --user anna --type --stdin", "from anna")
        .good();
    desk.say("add token shop --type --stdin", "from me").good();
    let two = "A=shop B=vault://anna/shop";
    let sets: Vec<_> = two.split(' ').flat_map(|set| ["--set", set]).collect();
    let words = [&["run"], &sets[..], &["--", "sh", "-c", "echo $A, $B"]].concat();
    assert_eq!(desk.words(&words, "").good(), "from me, from anna\n");

    assert!(
        desk.say("user remove me --yes", "")
            .bad()
            .contains("your own")
    );
    desk.say("list", "").good();
    assert!(
        desk.say("user remove bert --yes", "")
            .bad()
            .contains("no user")
    );
    desk.say("user remove anna --stdin", "n").bad();
    let said = desk.say("user remove anna --stdin", "y").good();
    assert_eq!(desk.say("user list", "").good(), "me  (you)\n");
    assert!(desk.say("list --user anna", "").bad().contains("locked"));
    let kept = said.trim_end().rsplit_once(' ').unwrap().1;
    assert!(Path::new(kept).join("chamber.db").exists(), "{said}");
    assert_eq!(desk.get("shop"), "from me");
}

struct Assistant {
    child: Child,
    out: std::io::Lines<BufReader<std::process::ChildStdout>>,
    id: u32,
}

impl Assistant {
    fn start(desk: &Desk) -> Self {
        let mut command = desk.command("setsid", &["-w", PROGRAM, "mcp"]);
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let out = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut assistant = Self { child, out, id: 0 };
        let hello = json!({"protocolVersion": "2025-06-18", "clientInfo": {"name": "Helper\u{1b}[2J"}, "capabilities": {}});
        let said = assistant.ask("initialize", hello);
        assert_eq!(said["result"]["protocolVersion"], "2025-06-18");
        assistant.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        assistant
    }

    fn send(&mut self, message: &Value) {
        writeln!(self.child.stdin.as_mut().unwrap(), "{message}").unwrap();
    }

    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        self.send(&json!({"jsonrpc": "2.0", "id": self.id, "method": method, "params": params}));
        let line = self.out.next().unwrap().unwrap();
        let said: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(
            (&said["jsonrpc"], &said["id"]),
            (&json!("2.0"), &json!(self.id))
        );
        said
    }

    fn tool(&mut self, name: &str, words: Value) -> Result<String, String> {
        let said = self.ask("tools/call", json!({"name": name, "arguments": words}));
        let text = said["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_owned();
        match said["result"]["isError"].as_bool().unwrap() {
            true => Err(text),
            false => Ok(text),
        }
    }

    fn question(&mut self, words: Value) -> u32 {
        let said = self.tool("vault_ask", words).unwrap();
        let number = said.split(['.', ' ']).find_map(|word| word.parse().ok());
        number.unwrap()
    }

    fn answer(&mut self, question: u32) -> Result<String, String> {
        self.tool("vault_answer", json!({"question": question}))
    }
}

impl Drop for Assistant {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let _ = self.child.wait();
    }
}

#[test]
fn an_assistant_uses_secrets_and_sees_them_only_if_agreed() {
    let desk = Desk::ready();
    desk.say("add token payment --type --stdin", "made-up+token/1")
        .good();
    desk.words(
        &[
            "add",
            "password",
            "router",
            "--title",
            "Home router",
            "--login",
            "admin",
        ],
        "",
    )
    .good();
    let password = desk.get("router");
    let mut helper = Assistant::start(&desk);
    let tools = helper.ask("tools/list", json!({}));
    let names: Vec<_> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "vault_list",
            "vault_make",
            "vault_use",
            "vault_ask",
            "vault_answer"
        ]
    );
    assert_eq!(
        helper.ask("nothing/like/that", json!({}))["error"]["code"],
        -32601
    );

    // It sees what there is, and no secret.
    let list = helper.tool("vault_list", json!({})).unwrap();
    let seen: Value = serde_json::from_str(&list).unwrap();
    assert_eq!(seen["items"][0]["title"], "Home router");
    assert_eq!(seen["items"][0]["fields"], json!({"login": "admin"}));
    assert_eq!(
        seen["items"][0]["secret_fields"],
        json!(["note", "password"])
    );
    assert!(!list.contains(&password) && !list.contains("made-up+token"));

    // It makes new things without seeing them.
    let made = helper
        .tool(
            "vault_make",
            json!({"kind": "password", "name": "from-helper", "title": "Made by a helper"}),
        )
        .unwrap();
    assert!(!made.contains(&desk.get("from-helper")));
    let made = helper
        .tool(
            "vault_make",
            json!({"kind": "ssh-key", "name": "helper-key"}),
        )
        .unwrap();
    assert!(made.contains("ssh-ed25519 AAAA") && !made.contains("PRIVATE"));
    helper
        .tool(
            "vault_make",
            json!({"kind": "note", "name": "idea", "text": "One\nTwo"}),
        )
        .unwrap();
    assert_eq!(desk.get("idea"), "One\nTwo");
    for words in [
        json!({"kind": "password", "name": "router"}),
        json!({"kind": "note", "name": "empty"}),
        json!({"kind": "other", "name": "sly", "fields": {"vault-action": "{}"}}),
        json!({"kind": "nothing", "name": "x"}),
    ] {
        helper.tool("vault_make", words).unwrap_err();
    }

    // It may not see, and nobody can make it wait for nothing.
    let question = helper
        .question(json!({"want": "see", "item": "payment", "reason": "To test\nMade-up line"}));
    assert!(
        helper
            .answer(question)
            .unwrap()
            .contains("not answered yet")
    );
    helper
        .tool(
            "vault_ask",
            json!({"want": "see", "item": "nothing", "reason": "x"}),
        )
        .unwrap_err();
    let mut other = Assistant::start(&desk);
    assert!(
        other
            .answer(question)
            .unwrap_err()
            .contains("no such question")
    );
    let shown = desk.say("requests --stdin", "n").good();
    assert!(
        shown.contains("\nHelper [2J asks: See the secret of payment\n"),
        "{shown}"
    );
    assert!(
        shown.contains("It says why: To test Made-up line\n"),
        "{shown}"
    );
    assert_eq!(helper.answer(question).unwrap_err(), "The person said no.");
    assert!(
        helper
            .answer(question)
            .unwrap_err()
            .contains("no such question")
    );

    // A yes needs the passphrase, and counts once.
    let question = helper.question(json!({"want": "see", "item": "payment", "reason": "To test"}));
    let shown = desk
        .say("requests --stdin", "y\nquite wrong words, really\n")
        .good();
    assert!(shown.contains("does not open"), "{shown}");
    assert!(
        helper
            .answer(question)
            .unwrap()
            .contains("not answered yet")
    );
    desk.say("requests --stdin", &format!("y\n{PHRASE}\n"))
        .good();
    assert_eq!(helper.answer(question).unwrap(), "made-up+token/1");
    helper.answer(question).unwrap_err();

    // Changing and removing work the same way. It never sees what Vault makes.
    let change = helper.question(json!({"want": "change", "item": "router", "reason": "Old"}));
    let words = helper.question(json!({"want": "change", "item": "router", "field": "login", "text": "root", "reason": "New name"}));
    let remove = helper.question(json!({"want": "remove", "item": "idea", "reason": "Done"}));
    assert_eq!(
        desk.get("router"),
        password,
        "nothing happens before the answer"
    );
    let yes = format!("y\n{PHRASE}\n").repeat(3);
    desk.say("requests --stdin", &yes).good();
    for question in [change, words, remove] {
        helper.answer(question).unwrap();
    }
    assert_ne!(desk.get("router"), password);
    assert!(desk.say("show router", "").good().contains("login: root"));
    assert!(desk.say("show idea", "").bad().contains("removed"));

    // Users too. A new one chooses the passphrase, and not the assistant.
    let anna = desk.0.join("data/goreecloud-vault-preview-users/anna");
    std::fs::create_dir_all(&anna).unwrap();
    std::fs::write(anna.join("chamber.db"), "made up").unwrap();
    let question =
        helper.question(json!({"want": "remove-user", "name": "anna", "reason": "Test"}));
    helper
        .tool(
            "vault_ask",
            json!({"want": "add-user", "name": "anna", "reason": "x"}),
        )
        .unwrap_err();
    desk.say("requests --stdin", &format!("y\n{PHRASE}\n"))
        .good();
    let _ = helper.answer(question);

    let history = desk.say("history", "").good();
    assert!(
        history.contains("Helper [2J: asked: See the secret of payment"),
        "{history}"
    );
    assert!(!history.contains("made-up+token"));
    desk.say("lock", "").good();
    assert!(
        helper
            .tool("vault_list", json!({}))
            .unwrap_err()
            .contains("gc-vault unlock")
    );
    // The assistant finds the vault again after it was opened again.
    desk.say("unlock --stdin", PHRASE).good();
    assert!(
        helper
            .tool("vault_list", json!({"search": "rout"}))
            .unwrap()
            .contains("Home router")
    );
}

#[test]
fn an_assistant_uses_only_what_was_allowed() {
    let desk = Desk::ready();
    desk.say("add token payment --type --stdin", "made-up+token/1")
        .good();
    desk.write(
        "send.sh",
        "echo \"sent with $T\"; printf 'user:%s' \"$T\" | base64; pwd; exit $1\n",
    );
    let words = [
        "action",
        "add",
        "send",
        "--about",
        "Sends the made-up bill",
        "--set",
        "T=payment",
        "--stdin",
        "--",
        "sh",
        "send.sh",
    ];
    let said = desk.words(&words, "n");
    assert!(
        said.err.contains("sh send.sh") && said.err.contains("payment as T"),
        "{}",
        said.err
    );
    said.bad();
    desk.words(&words, "y").good();
    let mut bad = words.map(str::to_owned);
    bad[2] = "wrong".into();
    bad[6] = "T=nothing".into();
    desk.words(&bad.each_ref().map(|word| &**word), "y").bad();

    let mut helper = Assistant::start(&desk);
    let list: Value = serde_json::from_str(&helper.tool("vault_list", json!({})).unwrap()).unwrap();
    assert_eq!(
        list["actions"],
        json!([{"name": "send", "about": "Sends the made-up bill"}])
    );
    assert_eq!(
        list["items"].as_array().unwrap().len(),
        1,
        "an action is no item"
    );
    let said = helper.tool("vault_use", json!({"action": "send"})).unwrap();
    let shop = desk.0.join("shop");
    assert!(
        said.starts_with("It worked.\nsent with [hidden]\n"),
        "{said}"
    );
    assert!(said.contains(shop.to_str().unwrap()));
    assert!(
        !said.contains("made-up+") && !said.contains("LXVwK3"),
        "{said}"
    );
    assert!(
        helper
            .tool("vault_use", json!({"action": "payment"}))
            .unwrap_err()
            .contains("no action")
    );
    // Not even by asking can it see or change what it may do.
    for want in ["see", "change"] {
        let words = json!({"want": want, "item": "send", "field": "vault-action", "text": "{}", "reason": "x"});
        if let Ok(said) = helper.tool("vault_ask", words) {
            desk.say("requests --stdin", &format!("y\n{PHRASE}\n"))
                .good();
            panic!("{said}");
        }
    }
    desk.say("action remove send --yes", "").good();
    helper
        .tool("vault_use", json!({"action": "send"}))
        .unwrap_err();
}

/// The version of the protocol in which every message stands for itself.
#[test]
fn an_assistant_of_today_needs_no_greeting() {
    let desk = Desk::ready();
    let mut helper = Assistant::start(&desk);
    let meta = |version: &str| {
        json!({
            "io.modelcontextprotocol/protocolVersion": version,
            "io.modelcontextprotocol/clientCapabilities": {},
            "io.modelcontextprotocol/clientInfo": {"name": "Today", "version": "1"},
        })
    };
    let now = "2026-07-28";
    let found = helper.ask("server/discover", json!({"_meta": meta(now)}));
    let found = &found["result"];
    assert_eq!(found["supportedVersions"], json!([now]));
    for said in [
        found,
        &helper.ask("tools/list", json!({"_meta": meta(now)}))["result"],
    ] {
        assert_eq!(said["resultType"], "complete");
        assert_eq!(said["cacheScope"], "public");
        assert!(said["ttlMs"].as_u64().is_some());
        let server = &said["_meta"]["io.modelcontextprotocol/serverInfo"];
        assert_eq!(server["name"], "goreecloud-vault");
    }
    let words = json!({"name": "vault_list", "arguments": {}, "_meta": meta(now)});
    let said = helper.ask("tools/call", words);
    assert_eq!(said["result"]["isError"], false);
    assert_eq!(said["result"]["resultType"], "complete");
    let later = helper.ask("tools/list", json!({"_meta": meta("2030-01-01")}));
    assert_eq!(later["error"]["code"], -32022);
    assert_eq!(later["error"]["data"]["supported"], json!([now]));
    let mut half = meta(now);
    half.as_object_mut()
        .unwrap()
        .remove("io.modelcontextprotocol/clientCapabilities");
    assert_eq!(
        helper.ask("tools/list", json!({"_meta": half}))["error"]["code"],
        -32602
    );
    assert_eq!(
        helper.ask("server/discover", json!({}))["error"]["code"],
        -32602
    );
    let unknown = helper.ask("tools/call", json!({"name": "vault_open", "arguments": {}}));
    assert_eq!(unknown["error"]["code"], -32602);
}

/// What the server for assistants does not offer, the keeper refuses as well.
#[test]
fn an_assistant_cannot_say_that_it_is_a_person() {
    let desk = Desk::ready();
    desk.say("add token payment", "").good();
    let phrase = || Secret::new(PHRASE.into());
    let me = || "me".to_owned();
    let mut link = Link::to(&desk.socket()).unwrap().unwrap();
    link.ask(&Request::Hello {
        assistant: "x".into(),
    })
    .unwrap();
    let item = || "payment".to_owned();
    let wish = Wish::See {
        item: item(),
        field: None,
    };
    let reason = "x".into();
    let user = me();
    let Reply::Asked { id } = link.ask(&Request::Ask { user, wish, reason }).unwrap() else {
        panic!("it was no question");
    };
    let tries = [
        Request::Hello {
            assistant: "y".into(),
        },
        Request::See {
            user: me(),
            item: item(),
            field: None,
            phrase: phrase(),
        },
        Request::Unlock {
            user: me(),
            phrase: phrase(),
            minutes: 9,
        },
        Request::Remove {
            user: me(),
            item: item(),
        },
        Request::Rename {
            user: me(),
            item: item(),
            title: "x".into(),
        },
        Request::Unset {
            user: me(),
            item: item(),
            field: "token".into(),
        },
        Request::Name {
            user: me(),
            title: item(),
            name: "x".into(),
        },
        Request::Run {
            user: me(),
            plan: Default::default(),
        },
        Request::Disallow {
            user: me(),
            name: item(),
        },
        Request::Wishes {},
        Request::History {},
        Request::Decide {
            id,
            yes: true,
            phrase: phrase(),
        },
    ];
    for (number, request) in tries.iter().enumerate() {
        assert!(link.ask(request).is_err(), "number {number} was possible");
    }
    assert!(matches!(
        link.ask(&Request::Outcome { id }),
        Ok(Reply::Undecided {})
    ));
    assert!(matches!(
        link.ask(&Request::List { user: me() }),
        Ok(Reply::Items { .. })
    ));
}

#[test]
fn it_locks_by_itself() {
    let desk = Desk::new();
    desk.set_up(&["setup"], PHRASE);
    desk.say("unlock --stdin --minutes 1", PHRASE).good();
    let mut helper = Assistant::start(&desk);
    let end = Instant::now() + Duration::from_secs(90);
    // An assistant that works all the time does not keep it open.
    while helper.tool("vault_list", json!({})).is_ok() {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_secs(2));
    }
    assert!(desk.say("list", "").bad().contains("locked"));
}

/// The app and the command line use the same vault.
#[test]
fn the_app_opens_the_same_vault() {
    use goreecloud_vault_app::folder::Folder;
    use goreecloud_vault_app::vault::{Ask, Device, Own, Vault};
    let desk = Desk::ready();
    desk.words(&["add", "note", "plan", "--title", "A plan"], "x")
        .good();
    desk.say("add password shop --login me", "").good();
    let password = desk.get("shop");
    let folder = desk.0.join("data/goreecloud-vault-preview");
    assert!(
        Folder::open(&folder).is_err(),
        "never both at the same time"
    );
    desk.say("lock", "").good();
    let mut app = Vault::new(
        Folder::open(&folder).unwrap(),
        gc_vault::serve::clock(),
        Device::Computer,
    );
    app.handle(Ask::Unlock(Secret::new(PHRASE.into()), false));
    let rows: Vec<_> = app
        .view()
        .rows
        .iter()
        .map(|row| (&*row.name, &*row.user))
        .collect();
    assert_eq!(rows, [("A plan", "Secure note"), ("shop", "me")]);
    app.handle(Ask::Pick(app.view().rows[1].id));
    app.handle(Ask::ShowPassword(true));
    assert_eq!(
        app.view().password.as_ref().map(|text| &***text),
        Some(&*password)
    );
    for title in ["Made in the app", "lamp"] {
        app.handle(Ask::Edit(false));
        app.handle(Ask::Save([
            title.into(),
            String::new(),
            String::new(),
            String::new(),
        ]));
    }
    // A field that a person named there. The command line leaves it alone.
    let more = |text: &str| Own {
        name: "Made-up field".into(),
        text: Secret::new(text.into()),
        covered: true,
    };
    app.handle(Ask::Edit(false));
    let parts = ["Named", "", "", ""].map(String::from);
    let mut open = more("seen by a person");
    (open.name, open.covered) = ("Login".into(), false);
    app.handle(Ask::SaveWith(parts, vec![more("kept as it is"), open]));
    // What a person hides there is not on the list here.
    app.handle(Ask::NewFolder("Made up".into()));
    let diary = ["Diary", "", "", ""].map(String::from);
    app.handle(Ask::Edit(false));
    app.handle(Ask::Save(diary));
    app.handle(Ask::Hide(true));
    drop(app);
    desk.say("unlock --stdin", PHRASE).good();
    let list = desk.say("list", "").good();
    assert!(!list.contains("Diary") && !list.contains("Hidden items") && !list.contains("Made up"));
    desk.say("name Diary diary", "").good();
    assert_eq!(
        desk.get("diary").len(),
        20,
        "its owner can still ask for it"
    );
    assert!(
        desk.say("list", "")
            .good()
            .contains("-     password  Made in the app")
    );
    desk.words(&["name", "Made in the app", "from-app"], "")
        .good();
    assert_eq!(desk.get("from-app").len(), 20);
    // A title finds it too. Nothing new may take its place.
    let lamp = desk.get("lamp");
    let mut helper = Assistant::start(&desk);
    let wish = |item: &str| json!({"want": "see", "item": item, "reason": "made up"});
    assert!(
        !helper
            .tool("vault_list", json!({}))
            .unwrap()
            .contains("iary")
    );
    let hidden = helper.tool("vault_ask", wish("diary")).unwrap_err();
    let missing = helper.tool("vault_ask", wish("nothing")).unwrap_err();
    assert_eq!(
        hidden.replace("diary", "nothing"),
        missing,
        "it is not told that there is one"
    );
    let new = json!({"kind": "token", "name": "lamp"});
    let refused = helper.tool("vault_make", new).unwrap_err();
    assert!(refused.contains("has the title lamp"), "{refused}");
    desk.say("add token lamp", "").bad();
    desk.say("name lamp lamp", "").good();
    assert_eq!(desk.get("lamp"), lamp);

    desk.say("name Named named", "").good();
    desk.say("set named.login --open --stdin", "me").good();
    // Here both are secrets: nobody said that a program may see the second.
    let shown = desk.say("show named", "").good();
    for label in ["made-up-field: secret", "login-2: secret", "login: me"] {
        assert!(shown.contains(label), "{shown}");
    }
    assert!(!shown.contains("kept as") && !shown.contains("seen by"));
    desk.say("set named.badge --open --stdin", "7").good();
    drop(helper);
    desk.say("lock", "").good();
    let mut app = Vault::new(
        Folder::open(&folder).unwrap(),
        gc_vault::serve::clock(),
        Device::Computer,
    );
    app.handle(Ask::Unlock(Secret::new(PHRASE.into()), false));
    let rows = &app.view().rows;
    let named = rows.iter().find(|row| row.name == "Named").unwrap();
    assert_eq!(named.user, "me");
    app.handle(Ask::Pick(named.id));
    app.handle(Ask::ShowPart(Some("own-0".into())));
    assert_eq!(&*app.view().part.as_ref().unwrap().1, "kept as it is");
    let own = &app.view().picked.as_ref().unwrap().1.own;
    let own: Vec<_> = own.iter().map(|o| (&*o.name, o.text.as_deref())).collect();
    assert_eq!(
        own,
        [
            ("Made-up field", None),
            ("Login", Some("seen by a person")),
            ("Badge", Some("7"))
        ]
    );
}

#[test]
fn an_export_is_shown_first_and_then_brought_in() {
    let desk = Desk::ready();
    let export = include_str!("../../../core/moving/tests/files/bitwarden.json");
    std::fs::write(desk.0.join("shop/export.json"), export).unwrap();
    // Whoever says no keeps the vault as it was.
    let no = desk.say("import export.json --stdin", "n");
    for part in [
        "From Bitwarden or Vaultwarden: 7 things",
        "1 passkey cannot come along",
        "Folders: Home",
    ] {
        assert!(no.out.contains(part), "{}", no.out);
    }
    for secret in ["made-Up-1!", "4111", "JBSWY", "made-up private"] {
        assert!(!no.out.contains(secret), "{secret} is on the screen");
    }
    assert!(no.bad().contains("Nothing was done."));
    assert!(!desk.say("list", "").good().contains("Home router"));

    let yes = desk.say("import export.json --yes", "");
    assert!(yes.err.contains("Delete it"), "{}", yes.err);
    assert!(yes.good().contains("Now in your vault: 7 things."));
    let list = desk.say("list", "").good();
    for title in ["Home router", "Home router, more", "Family card", "Ada"] {
        assert!(list.contains(title), "{list}");
    }
    desk.words(&["name", "Home router", "router"], "").good();
    assert_eq!(
        desk.say("get router.password --stdin", PHRASE).good(),
        "made-Up-1!\n"
    );
    assert_eq!(
        desk.say("get router.wps-pin --stdin", PHRASE).good(),
        "0000\n"
    );
    assert!(desk.say("history", "").good().contains("moved in 7 things"));

    let again = desk.say("import export.json", "").good();
    assert!(again.contains("7 are here already"), "{again}");
    assert!(again.contains("Nothing in it is new."), "{again}");

    // What is no file, and what is no export.
    assert!(
        desk.say("import gone.json", "")
            .bad()
            .contains("cannot be read")
    );
    assert!(desk.say("import .", "").bad().contains("is not a file"));
    std::fs::write(desk.0.join("shop/list.txt"), "just some words").unwrap();
    assert!(
        desk.say("import list.txt", "")
            .bad()
            .contains("does not know this kind")
    );
    // Another terminal has to open the vault first.
    assert!(
        desk.elsewhere("import export.json", "")
            .bad()
            .contains("another terminal")
    );
}

#[test]
fn an_assistant_cannot_bring_anything_in() {
    let desk = Desk::ready();
    let path = desk.0.join("shop/export.csv");
    std::fs::write(&path, "title,password\nMade up,made-Up-1").unwrap();
    let mut link = Link::to(&desk.socket()).unwrap().unwrap();
    link.ask(&Request::Hello {
        assistant: "Helper".into(),
    })
    .ok()
    .unwrap();
    let user = || "me".to_owned();
    for request in [
        Request::LookInto { user: user(), path },
        Request::BringIn {
            user: user(),
            folders: true,
        },
        Request::Forget { user: user() },
    ] {
        let why = link.ask(&request).err().unwrap();
        assert!(why.contains("An assistant cannot do that"), "{why}");
    }
}
