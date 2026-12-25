// SPDX-License-Identifier: GPL-3.0-only
//! `gc-vault`: what a person types.

#![forbid(unsafe_code)]

use gc_vault::action::{self, Action};
use gc_vault::project::{Plan, Source, Wanted, read, variable};
use gc_vault::store::{Item, Kind};
use gc_vault::terminal::Person;
use gc_vault::users::{ME, Users};
use gc_vault::wire::{Link, NewField, Reply, Request, Value};
use gc_vault::{Done, mcp, serve};
use goreecloud_vault_app::folder::Folder;
use goreecloud_vault_app::vault::{Secret, explain};
use goreecloud_vault_app::when;
use goreecloud_vault_chamber::live::LiveChamber;
use goreecloud_vault_chamber::unlock::{MIN_PASSPHRASE_CHARS, Passphrase, Proposal};
use goreecloud_vault_records::kinds::Form;
use std::os::unix::process::CommandExt;
use std::process::{Command, ExitCode};

const HELP: &str = "\
GoreeCloud Vault on the command line. A preview: use made-up data only.

Your vault
  gc-vault setup                    Make your vault, or finish with the app's one
  gc-vault unlock                   Open it in this terminal   [--minutes 15]
  gc-vault lock                     Close it, and end what programs may still use
  gc-vault status                   What is open, and who is waiting for you
  gc-vault history                  What was done since it was opened

What is in it
  gc-vault list [WORD]              Names and titles, never secrets
  gc-vault show NAME                Everything about it that is not secret
  gc-vault get NAME[.FIELD]         See a secret. Asks for the passphrase again
  gc-vault add password NAME        Vault makes it     [--length 20] [--no-symbols]
  gc-vault add token NAME           Vault makes it
  gc-vault add ssh-key NAME         Vault makes it, and shows the public part
  gc-vault add note NAME            Reads the text until Ctrl-D
  gc-vault add card NAME            Asks for each field   [--with FIELD=TEXT]
                                    The same for bank, person, wifi and more
  gc-vault kinds [KIND]             All kinds, or the fields of one
  gc-vault add other NAME           A record of your own, for set
      [--title TEXT] [--login TEXT] [--site TEXT] [--comment TEXT]
      [--type]                      Type the password or token yourself
  gc-vault set NAME.FIELD           Type a new text    [--make] [--open]
  gc-vault set NAME --title TEXT    Give it another title
  gc-vault name TITLE NAME          Name something that you made in the app
  gc-vault remove NAME[.FIELD]      Asks first
  gc-vault import FILE              From 1Password, Bitwarden, Proton Pass and others.
      [--no-folders]                Shows what is in the file, and asks first

Using secrets without typing them
  gc-vault run -- PROGRAM ...       With the secrets that vault.env names
      [--file FILE] [--set VAR=NAME.FIELD] [--fill FILE] [--ssh NAME]

Users of this computer
  gc-vault user list
  gc-vault user add NAME            With a vault, passphrase and recovery key of its own
  gc-vault user remove NAME         Asks first, and keeps the vault aside

Assistants
  gc-vault mcp                      For the settings of an AI assistant
  gc-vault requests                 Answer what assistants ask for
  gc-vault action list
  gc-vault action add NAME --about TEXT [as for run] -- PROGRAM ...
  gc-vault action try NAME
  gc-vault action remove NAME

Everywhere
  --user NAME    The vault of another user
  --stdin        Read passphrases and answers from standard input, one line each
  --yes          Agree beforehand

A secret is never a word of a command: others could see it, and your shell keeps it.
";

/// The words of a command, with its options taken out.
struct Words {
    plain: Vec<String>,
    options: Vec<(String, Option<String>)>,
    /// Everything after `--`.
    program: Vec<String>,
}

const WITH_TEXT: [&str; 13] = [
    "about", "comment", "file", "fill", "length", "login", "minutes", "set", "site", "ssh",
    "title", "user", "with",
];
const ALONE: [&str; 7] = [
    "make",
    "no-folders",
    "no-symbols",
    "open",
    "stdin",
    "type",
    "yes",
];

impl Words {
    fn split(mut words: impl Iterator<Item = String>) -> Done<Self> {
        let mut found = Self {
            plain: Vec::new(),
            options: Vec::new(),
            program: Vec::new(),
        };
        while let Some(word) = words.next() {
            if word == "--" {
                found.program = words.collect();
                break;
            }
            let Some(option) = word.strip_prefix("--") else {
                found.plain.push(word);
                continue;
            };
            let (name, text) = match option.split_once('=') {
                Some((name, text)) => (name, Some(text.to_owned())),
                None => (option, None),
            };
            let text = match (WITH_TEXT.contains(&name), ALONE.contains(&name), text) {
                (true, _, Some(text)) => Some(text),
                (true, _, None) => Some(words.next().ok_or(format!("--{name} needs a text."))?),
                (_, true, None) => None,
                _ => {
                    return Err(format!(
                        "There is no option --{name} like that. See: gc-vault help"
                    ));
                }
            };
            found.options.push((name.to_owned(), text));
        }
        Ok(found)
    }

    fn has(&self, name: &str) -> bool {
        self.options.iter().any(|(option, _)| option == name)
    }

    fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        let fits = self
            .options
            .iter()
            .filter(move |(option, _)| option == name);
        fits.filter_map(|(_, text)| text.as_deref())
    }

    fn one<'a>(&'a self, name: &'a str) -> Option<&'a str> {
        self.all(name).last()
    }

    fn number(&self, name: &str, usual: u64) -> Done<u64> {
        match self.one(name) {
            None => Ok(usual),
            Some(text) => text
                .parse()
                .map_err(|_| format!("--{name} needs a number.")),
        }
    }

    /// Refuse what the command does not know, instead of ignoring it.
    fn only(&self, options: &[&str]) -> Done<()> {
        let known =
            |name: &str| ["user", "stdin", "yes"].contains(&name) || options.contains(&name);
        match self.options.iter().find(|(name, _)| !known(name)) {
            Some((name, _)) => Err(format!("--{name} does nothing here. See: gc-vault help")),
            None => Ok(()),
        }
    }

    fn user(&self) -> String {
        self.one("user").unwrap_or(ME).to_owned()
    }

    fn person(&self) -> Person {
        Person {
            lines: self.has("stdin"),
            yes: self.has("yes"),
        }
    }
}

const ODD: &str = "Vault gave an unexpected answer.";

fn link() -> Done<Link> {
    Link::to(&serve::socket(&serve::runtime()?))?
        .ok_or("Your vault is locked. Open it with: gc-vault unlock".into())
}

fn ask(request: &Request) -> Done<Reply> {
    link()?.ask(request)
}

/// Ask for something that is only done or not.
fn order(request: &Request) -> Done<()> {
    match ask(request)? {
        Reply::Done { text } => {
            println!("{text}");
            Ok(())
        }
        _ => Err(ODD.into()),
    }
}

fn now() -> u64 {
    serve::clock()()
}

fn setup(users: &Users, user: &str, person: Person) -> Done<()> {
    let folder = Folder::open(&users.folder(user)?)?;
    if folder.used() {
        return Err(match user {
            ME => "You have a vault already. Open it with: gc-vault unlock".into(),
            user => format!("There is a user called {user}."),
        });
    }
    eprintln!(
        "Preview: use a made-up passphrase that you use nowhere else, and made-up data only."
    );
    eprintln!(
        "Choose a passphrase with at least {MIN_PASSPHRASE_CHARS} characters. Nobody can reset it for you."
    );
    let typed = person.secret("Passphrase")?;
    let phrase = Passphrase::new(&typed).map_err(|_| {
        format!("Use at least {MIN_PASSPHRASE_CHARS} characters that every keyboard can type.")
    })?;
    if !person.lines && person.secret("The same once more")? != typed {
        return Err("Those were two different passphrases. Nothing was made.".into());
    }
    let proposal =
        Proposal::new(&phrase).map_err(|_| "There is too little free memory. Nothing was made.")?;
    eprintln!(
        "\nWrite this recovery key on paper. It opens the vault if you forget the passphrase."
    );
    println!("\n    {}\n", *proposal.recovery_text());
    let key = loop {
        let typed = person.secret("Type it from the paper (nothing is shown)")?;
        match proposal.confirm(&typed) {
            Some(key) => break key,
            None if person.lines => return Err("That is not the recovery key.".into()),
            None => eprintln!("That is not it. Look at each group again."),
        }
    };
    let made = LiveChamber::create(
        &folder.chamber(),
        key,
        folder.counter(),
        gc_vault::store::chamber(),
    );
    made.map_err(|error| explain(error).to_owned())?;
    println!(
        "The vault is ready. Open it with: gc-vault unlock{}",
        match user {
            ME => String::new(),
            user => format!(" --user {user}"),
        }
    );
    Ok(())
}

fn unlock(words: &Words) -> Done<()> {
    let user = words.user();
    let phrase = words.person().secret("Passphrase")?;
    let minutes = words.number("minutes", 15)?;
    let mut link = serve::start(&serve::runtime()?)?;
    let request = Request::Unlock {
        user,
        phrase,
        minutes,
    };
    match link.ask(&request)? {
        Reply::Done { text } => println!("{text}"),
        _ => return Err(ODD.into()),
    }
    Ok(())
}

fn status() -> Done<()> {
    let runtime = serve::runtime()?;
    let Some(mut link) = Link::to(&serve::socket(&runtime))? else {
        println!("Everything is locked.");
        return Ok(());
    };
    let Reply::Status { open, waiting } = link.ask(&Request::Status {})? else {
        return Err(ODD.into());
    };
    if open.is_empty() {
        println!("Everything is locked.");
    }
    for vault in &open {
        let place = if vault.here {
            "in this terminal"
        } else {
            "in another terminal"
        };
        println!(
            "{}: open {place}, locks after {} minutes without use",
            vault.user, vault.minutes
        );
    }
    if waiting > 0 {
        println!("Assistants wait for {waiting} answers from you: gc-vault requests");
    }
    Ok(())
}

fn list(words: &Words) -> Done<()> {
    let user = words.user();
    let Reply::Items { items } = ask(&Request::List { user })? else {
        return Err(ODD.into());
    };
    let search = words.plain.get(1).map(|word| word.to_lowercase());
    let fits = |item: &&Item| {
        let name = item.name.as_deref().unwrap_or_default();
        let title = item.title.to_lowercase();
        let word = search.as_deref().unwrap_or_default();
        name.contains(word) || title.contains(word)
    };
    let items: Vec<_> = items.iter().filter(fits).collect();
    let name = |item: &Item| item.name.clone().unwrap_or("-".into());
    let wide = items.iter().map(|item| name(item).len()).max().unwrap_or(0);
    let kinds = items.iter().map(|item| item.kind.called().len());
    let kinds = kinds.max().unwrap_or(0).max(8);
    for item in &items {
        let kind = item.kind.called();
        println!("{:wide$}  {kind:kinds$}  {}", name(item), item.title);
    }
    if items.is_empty() {
        eprintln!("There is nothing.");
    }
    if items.iter().any(|item| item.name.is_none()) {
        eprintln!("\n- has no name yet. Give it one with: gc-vault name TITLE NAME");
    }
    Ok(())
}

fn show(words: &Words) -> Done<()> {
    let item = words.plain.get(1).ok_or("Say what: gc-vault show NAME")?;
    let request = Request::Look {
        user: words.user(),
        item: item.clone(),
    };
    let Reply::Item { item } = ask(&request)? else {
        return Err(ODD.into());
    };
    println!("{} ({})", item.title, item.kind.called());
    println!("Changed {}", when::minute(item.changed, now()));
    for field in &item.fields {
        match &field.text {
            Some(text) if text.is_empty() => {}
            Some(text) => println!("{}: {text}", field.label),
            None => match &field.ending {
                Some(ending) => println!("{}: secret, ends with {ending}", field.label),
                None => println!("{}: secret", field.label),
            },
        }
    }
    Ok(())
}

/// `NAME` or `NAME.FIELD`. A title can have a dot in it, a name cannot.
fn place(words: &Words, example: &str) -> Done<(String, Option<String>)> {
    let text = words
        .plain
        .get(1)
        .ok_or(format!("Say what: gc-vault {example}"))?;
    Ok(match Wanted::parse(text) {
        Some(wanted) if wanted.user.is_none() => (wanted.item, wanted.field),
        _ => (text.clone(), None),
    })
}

fn get(words: &Words) -> Done<()> {
    let (item, field) = place(words, "get NAME.FIELD")?;
    let mut link = link()?;
    let request = Request::See {
        user: words.user(),
        item,
        field,
        phrase: words.person().secret("Passphrase, to see it")?,
    };
    match link.ask(&request)? {
        Reply::Secret { text } => println!("{}", *text),
        _ => return Err(ODD.into()),
    }
    Ok(())
}

fn given(label: &str, text: &str) -> NewField {
    NewField {
        label: label.into(),
        value: Value::Given(Secret::new(text.into())),
        secret: false,
    }
}

fn add(words: &Words) -> Done<()> {
    let [_, kind, name] = &words.plain[..] else {
        return Err("Say what: gc-vault add password NAME".into());
    };
    let kind = Kind::of_word(kind)
        .ok_or_else(|| format!("Vault does not know {kind}. See: gc-vault kinds"))?;
    // These five came first, and have options of their own.
    words.only(match kind {
        Kind::Password | Kind::Token | Kind::SshKey | Kind::Note | Kind::Other => &[
            "title",
            "login",
            "site",
            "comment",
            "length",
            "no-symbols",
            "type",
        ],
        _ => &["title", "with"],
    })?;
    let person = words.person();
    // Before anything is typed for nothing.
    let mut link = link()?;
    let mut fields = Vec::new();
    for label in ["login", "site", "comment"] {
        fields.extend(words.one(label).map(|text| given(label, text)));
    }
    let own = |what: &str| -> Done<Value> {
        eprintln!("Preview: only a made-up one.");
        person.secret(what).map(Value::Given)
    };
    let secret = match (kind, words.has("type")) {
        (Kind::Password, true) => Some(("password", own("Password")?)),
        (Kind::Token, true) => Some(("token", own("Token")?)),
        (Kind::Password, false) => {
            let length = usize::try_from(words.number("length", 20)?).unwrap_or(usize::MAX);
            let symbols = !words.has("no-symbols");
            Some(("password", Value::Password { length, symbols }))
        }
        (Kind::Token, false) => Some(("token", Value::Token)),
        (Kind::Note, _) => {
            use std::io::{IsTerminal, Read};
            if std::io::stdin().is_terminal() {
                eprintln!("Preview: made-up data only. Write the note, then press Ctrl-D.");
            }
            let mut text = Secret::new(String::with_capacity(64 * 1024));
            let read = std::io::stdin().lock().read_to_string(&mut text);
            read.map_err(|_| "The note is not text.")?;
            let text = Secret::new(text.trim_end_matches('\n').into());
            Some(("text", Value::Given(text)))
        }
        (Kind::SshKey | Kind::Other, _) => None,
        _ => {
            fields.extend(asked(words, kind)?);
            None
        }
    };
    fields.extend(secret.map(|(label, value)| NewField {
        label: label.into(),
        value,
        secret: true,
    }));
    let request = Request::Add {
        user: words.user(),
        kind,
        name: name.clone(),
        title: words.one("title").unwrap_or_default().into(),
        fields,
    };
    match link.ask(&request)? {
        Reply::Done { text } => println!("{text}"),
        _ => return Err(ODD.into()),
    }
    Ok(())
}

/// Every field that this kind usually has, one after the other.
fn asked(words: &Words, kind: Kind) -> Done<Vec<NewField>> {
    let person = words.person();
    let mut given = Vec::new();
    for text in words.all("with") {
        let (label, text) = text.split_once('=').ok_or("--with needs FIELD=TEXT.")?;
        let part = kind.part(label).ok_or_else(|| {
            let word = kind.facts().word;
            format!("There is no field {label}. See: gc-vault kinds {word}")
        })?;
        if part.secret {
            return Err(format!(
                "{label} is a secret, so it is never a word of a command. Vault asks for it."
            ));
        }
        given.push((label, text));
    }
    eprintln!("Preview: made-up data only. Press Enter to leave a field out.");
    let mut fields = Vec::new();
    for part in kind.facts().parts {
        let known = given.iter().find(|(label, _)| *label == part.label);
        let makes = part.label == "password";
        let question = match part.form {
            Form::Date => format!("{}, like 2026-12-24", part.name),
            Form::Month => format!("{}, like 2026-12", part.name),
            Form::Choice(all) => format!("{} ({})", part.name, all.join(", ")),
            _ if makes => format!("{} (Enter: Vault makes one)", part.name),
            _ => part.name.into(),
        };
        let text = match known {
            Some((_, text)) => Secret::new((*text).into()),
            None if part.secret => person.secret(&question)?,
            None => person.text(&question)?,
        };
        let value = match text.is_empty() {
            false => Value::Given(text),
            // Without symbols, because it is typed on televisions and phones.
            true if makes => Value::Password {
                length: 20,
                symbols: false,
            },
            true => continue,
        };
        fields.push(NewField {
            label: part.label.into(),
            value,
            secret: part.secret,
        });
    }
    Ok(fields)
}

fn kinds(words: &Words) -> Done<()> {
    let Some(word) = words.plain.get(1) else {
        for kind in Kind::ALL {
            println!("{:12} {}", kind.facts().word, kind.facts().name);
        }
        return Ok(());
    };
    let kind = Kind::of_word(word)
        .ok_or_else(|| format!("Vault does not know {word}. See: gc-vault kinds"))?;
    for part in kind.facts().parts {
        let secret = if part.secret { "  secret" } else { "" };
        println!("{:16} {}{secret}", part.label, part.name);
    }
    if kind == Kind::Other {
        println!("It has the fields that you give it: gc-vault set NAME.FIELD");
    }
    Ok(())
}

fn set(words: &Words) -> Done<()> {
    let (item, field) = place(words, "set NAME.FIELD")?;
    let user = words.user();
    if let Some(title) = words.one("title") {
        let title = title.to_owned();
        return order(&Request::Rename { user, item, title });
    }
    let label = field.ok_or("Say which field: gc-vault set NAME.FIELD")?;
    let mut link = link()?;
    let value = match words.has("make") {
        true => Value::Token,
        false => {
            eprintln!("Preview: only made-up data.");
            Value::Given(
                words
                    .person()
                    .secret(&format!("New text for {item}.{label}"))?,
            )
        }
    };
    let new = NewField {
        label,
        value,
        secret: !words.has("open"),
    };
    match link.ask(&Request::Set { user, item, new })? {
        Reply::Done { text } => println!("{text}"),
        _ => return Err(ODD.into()),
    }
    Ok(())
}

fn remove(words: &Words) -> Done<()> {
    let (item, field) = place(words, "remove NAME")?;
    let (user, person) = (words.user(), words.person());
    let look = Request::Look {
        user: user.clone(),
        item: item.clone(),
    };
    let Reply::Item { item: found } = ask(&look)? else {
        return Err(ODD.into());
    };
    if let Some(field) = field {
        person.agrees(&format!("Remove {field} from {}?", found.title))?;
        return order(&Request::Unset { user, item, field });
    }
    person.agrees(&format!(
        "Remove the {} {}? It is gone for good, and its name is not given again.",
        found.kind.called(),
        found.title
    ))?;
    order(&Request::Remove { user, item })
}

/// First look, then store.
fn import(words: &Words) -> Done<()> {
    let [_, file] = &words.plain[..] else {
        return Err("Say which file: gc-vault import FILE".into());
    };
    // The one who reads it is in another folder.
    let path = std::fs::canonicalize(file);
    let path = path.map_err(|error| format!("{file} cannot be read: {error}."))?;
    let (user, person) = (words.user(), words.person());
    let mut link = link()?;
    let look = Request::LookInto {
        user: user.clone(),
        path: path.clone(),
    };
    let Reply::Found { text, new } = link.ask(&look)? else {
        return Err(ODD.into());
    };
    println!("{text}\n");
    if new == 0 {
        println!("Nothing in it is new.");
        return order(&Request::Forget { user });
    }
    eprintln!("Preview: only made-up data. Do not bring your real vault here yet.");
    if let Err(why) = person.agrees(&format!("Bring in what is new, {new} of them?")) {
        link.ask(&Request::Forget { user })?;
        return Err(why);
    }
    let folders = !words.has("no-folders");
    match link.ask(&Request::BringIn { user, folders })? {
        Reply::Done { text } => println!("{text}"),
        _ => return Err(ODD.into()),
    }
    eprintln!(
        "\nThe file is still there, and shows every password to whoever opens it. Delete it once you have looked at your vault:\n  {}",
        path.display()
    );
    eprintln!("To use one of them in a project, give it a name: gc-vault name TITLE NAME");
    Ok(())
}

/// What a program gets, from the options and the files of the project.
fn plan(words: &Words) -> Done<(Plan, Vec<String>)> {
    let open = |path: &str| {
        let text = std::fs::read_to_string(path);
        text.map_err(|error| format!("{path} cannot be read: {error}."))
    };
    let mut plan = Plan::default();
    let mut projects: Vec<String> = words.all("file").map(str::to_owned).collect();
    let asked = ["file", "set", "fill", "ssh"]
        .iter()
        .any(|name| words.has(name));
    if !asked {
        if !std::path::Path::new("vault.env").exists() {
            return Err(
                "This folder has no vault.env. Name the secrets with --set VAR=NAME.FIELD, or write a vault.env."
                    .into(),
            );
        }
        projects.push("vault.env".into());
    }
    for path in &projects {
        let found = read(&open(path)?).map_err(|why| format!("{path}, {why}"))?;
        plan.env.extend(found);
    }
    for text in words.all("set") {
        let (name, value) = text.split_once('=').ok_or("--set needs VAR=NAME.FIELD")?;
        variable(name)?;
        let source = Source::parse(value).ok_or(
            "After --set VAR= comes the name of a secret, and never the secret itself: others can see the words of a command.",
        )?;
        plan.env.push((name.into(), source));
    }
    for path in words.all("fill") {
        plan.files.push((path.into(), open(path)?));
        projects.push(path.into());
    }
    for name in words.all("ssh") {
        let wanted = Wanted::parse(name).ok_or("--ssh needs the name of an SSH key.")?;
        plan.ssh.push(wanted);
    }
    // The last one counts, as in a shell.
    let mut seen = std::collections::BTreeSet::new();
    plan.env.reverse();
    plan.env.retain(|(name, _)| seen.insert(name.clone()));
    plan.env.reverse();
    Ok((plan, projects))
}

fn run(words: &Words) -> Done<()> {
    if words.program.is_empty() {
        return Err("Say which program after --, such as: gc-vault run -- npm start".into());
    }
    let (plan, projects) = plan(words)?;
    let mut link = link()?;
    // A project can come from anybody, and could name any of your secrets.
    if !projects.is_empty() {
        eprintln!(
            "{} would get from {}:",
            words.program[0],
            projects.join(" and ")
        );
        for wanted in plan.wants() {
            eprintln!("  {wanted}");
        }
        words.person().agrees("Give it these?")?;
    }
    let request = Request::Run {
        user: words.user(),
        plan,
    };
    let Reply::Ready { env, files } = link.ask(&request)? else {
        return Err(ODD.into());
    };
    let program = action::words(&words.program, &files);
    // The program keeps this connection, and with it its files and keys.
    let stream = link.into_stream();
    let kept = rustix::io::fcntl_setfd(&stream, rustix::io::FdFlags::empty());
    kept.map_err(|error| format!("The program cannot be started: {error}."))?;
    let error = Command::new(&program[0])
        .args(&program[1..])
        .envs(env.iter().map(|(name, value)| (name, &**value)))
        .exec();
    Err(format!("{} cannot be started: {error}.", program[0]))
}

fn user(words: &Words, users: &Users) -> Done<()> {
    let person = words.person();
    match &words.plain.iter().map(String::as_str).collect::<Vec<_>>()[1..] {
        [] | ["list"] => {
            for user in users.list() {
                println!("{user}{}", if user == ME { "  (you)" } else { "" });
            }
            Ok(())
        }
        ["add", name] => setup(users, name, person),
        ["remove", name] => {
            let name = (*name).to_owned();
            users.can_go(&name)?;
            person.agrees(&format!(
                "Remove the user {name}? The vault is moved aside, and not deleted."
            ))?;
            let runtime = serve::runtime()?;
            if let Some(mut link) = Link::to(&serve::socket(&runtime))? {
                link.ask(&Request::Lock {
                    user: Some(name.clone()),
                })?;
            }
            let kept = users.remove(&name, now())?;
            println!(
                "{name} is no longer a user. The vault is kept in {}",
                kept.display()
            );
            Ok(())
        }
        _ => Err("gc-vault user list, add NAME or remove NAME".into()),
    }
}

fn action(words: &Words) -> Done<()> {
    let (user, person) = (words.user(), words.person());
    match &words.plain.iter().map(String::as_str).collect::<Vec<_>>()[1..] {
        [] | ["list"] => {
            let Reply::Actions { actions } = ask(&Request::Actions { user })? else {
                return Err(ODD.into());
            };
            for action in &actions {
                println!("{}: {}\n    {}", action.name, action.about, action.text);
            }
            if actions.is_empty() {
                eprintln!("Assistants may use nothing yet.");
            }
            Ok(())
        }
        ["add", name] => {
            let about = words
                .one("about")
                .ok_or("Say with --about what it does. An assistant reads that.")?;
            if words.program.is_empty() {
                return Err("Say which program after --".into());
            }
            let (plan, _) = plan(words)?;
            let folder = std::env::current_dir();
            let folder = folder.map_err(|error| format!("This folder has no path: {error}."))?;
            eprintln!(
                "An assistant could then start, whenever your vault is open and without asking:"
            );
            eprintln!("  {}\n  in {}", words.program.join(" "), folder.display());
            for wanted in plan.wants() {
                eprintln!("  {wanted}");
            }
            eprintln!(
                "It gets what the program prints, with the secrets hidden. A program that changes a secret before printing it gives it away."
            );
            person.agrees("Allow this?")?;
            order(&Request::Allow {
                user,
                name: (*name).into(),
                action: Action {
                    about: about.into(),
                    plan,
                    program: words.program.clone(),
                    folder,
                },
            })
        }
        ["try", name] => {
            let name = (*name).into();
            let Reply::Output { text, code } = ask(&Request::Perform { user, name })? else {
                return Err(ODD.into());
            };
            print!("{text}");
            match code {
                Some(0) => Ok(()),
                Some(code) => Err(format!("It ended with the number {code}.")),
                None => Err("It was stopped.".into()),
            }
        }
        ["remove", name] => {
            person.agrees(&format!("Take back the action {name}?"))?;
            let name = (*name).into();
            order(&Request::Disallow { user, name })
        }
        _ => Err("gc-vault action list, add NAME, try NAME or remove NAME".into()),
    }
}

fn requests(words: &Words, users: &Users) -> Done<()> {
    let mut link = link()?;
    let Reply::Wishes { wishes } = link.ask(&Request::Wishes {})? else {
        return Err(ODD.into());
    };
    if wishes.is_empty() {
        println!("Nobody is waiting for you.");
    }
    let person = words.person();
    for wish in wishes {
        println!("\n{} asks: {}", wish.assistant, wish.text);
        if wish.user != ME {
            println!("In the vault of {}", wish.user);
        }
        println!("It says why: {}", wish.reason);
        let yes = person.agrees("Agree?").is_ok();
        let decided = (|| {
            let phrase = match yes {
                true => person.secret("Passphrase, to agree")?,
                false => Secret::default(),
            };
            if let (true, Some(name)) = (yes, &wish.add_user) {
                println!("The new user chooses a passphrase now.");
                setup(users, name, person)?;
            }
            let id = wish.id;
            link.ask(&Request::Decide { id, yes, phrase })
        })();
        match decided {
            Ok(Reply::Done { text }) => println!("{text}"),
            Ok(_) => println!("{ODD}"),
            Err(why) => println!("{why}"),
        }
    }
    Ok(())
}

fn start() -> Done<()> {
    let mut args = Vec::new();
    for word in std::env::args_os().skip(1) {
        args.push(
            word.into_string()
                .map_err(|_| "A word of the command is not text.")?,
        );
    }
    let words = Words::split(args.into_iter())?;
    let users = Users::here()?;
    let command = words.plain.first().map_or("help", String::as_str);
    words.only(match command {
        "unlock" => &["minutes"],
        "add" => &[
            "title",
            "login",
            "site",
            "comment",
            "length",
            "no-symbols",
            "type",
            "with",
        ],
        "set" => &["title", "make", "open"],
        "import" => &["no-folders"],
        "run" => &["file", "set", "fill", "ssh"],
        "action" => &["about", "file", "set", "fill", "ssh"],
        _ => &[],
    })?;
    if !words.program.is_empty() && !["run", "action"].contains(&command) {
        return Err("Only run and action start a program.".into());
    }
    let person = words.person();
    match command {
        "help" => {
            print!("{HELP}");
            Ok(())
        }
        "setup" => setup(&users, ME, person),
        "unlock" => unlock(&words),
        "lock" => match Link::to(&serve::socket(&serve::runtime()?))? {
            Some(_) => order(&Request::Lock {
                user: words.one("user").map(str::to_owned),
            }),
            None => {
                println!("Everything is locked.");
                Ok(())
            }
        },
        "status" => status(),
        "history" => match ask(&Request::History {})? {
            Reply::History { lines } => {
                lines.iter().for_each(|line| println!("{line}"));
                Ok(())
            }
            _ => Err(ODD.into()),
        },
        "list" => list(&words),
        "show" => show(&words),
        "kinds" => kinds(&words),
        "get" => get(&words),
        "add" => add(&words),
        "set" => set(&words),
        "name" => match &words.plain[1..] {
            [title, name] => order(&Request::Name {
                user: words.user(),
                title: title.clone(),
                name: name.clone(),
            }),
            _ => Err("gc-vault name TITLE NAME".into()),
        },
        "remove" => remove(&words),
        "import" => import(&words),
        "run" => run(&words),
        "user" => user(&words, &users),
        "action" => action(&words),
        "requests" => requests(&words, &users),
        "mcp" => mcp::run(serve::runtime()?),
        // Only started by `unlock`.
        "keep" => serve::keep(users),
        other => Err(format!("There is no command {other}. See: gc-vault help")),
    }
}

fn main() -> ExitCode {
    match start() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}
