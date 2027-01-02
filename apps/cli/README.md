# Vault on the command line, and for assistants

| Document control | Value |
| --- | --- |
| Internal revision | rev.4 |
| Last edited | 2027-01-02T12:29:02-06:00 |
| External edition | Not assigned |

A preview of `gc-vault`. **Made-up data only.** Its counter is an ordinary file, like that of [the Linux app](../linux/README.md), and it opens the same vault. Unlike the apps, it lets you type a password or token of your own. Type only made-up ones until Vault has a counter for real use.

It runs on Linux and needs Rust 1.99.1 to build:

```sh
cd apps/cli
cargo +1.99.1 build --release --locked    # makes target/release/gc-vault
gc-vault help
```

## Everyday use

```sh
gc-vault setup                                  # once
gc-vault unlock                                 # asks for the passphrase
gc-vault add password home-router --title "Home router" --login admin
gc-vault set home-router.front-door              # a field of your own, a secret
gc-vault add ssh-key deploy                     # shows the public part
gc-vault add note plan                          # reads until Ctrl-D
gc-vault list
gc-vault get home-router                        # asks for the passphrase again
gc-vault user add anna                          # a vault of her own
gc-vault lock
```

- A vault that you opened in one terminal is not open in another. It locks after 15 minutes without use.
- To *see* a secret, you type the passphrase again. To *use* one, you do not.
- A name, such as `home-router`, is never given twice, not even after its item was removed. A project can therefore not get another secret than it meant.
- `gc-vault user remove` moves the vault of a user aside. It deletes nothing.

## Kinds of items

```sh
gc-vault kinds                                  # all of them
gc-vault kinds card                             # the fields of one
gc-vault add card visa --title "Family card"    # asks for each field
gc-vault add wifi home --with network=Home      # does not ask for that one
```

- Vault asks for one field after the other. Enter leaves one out. Each is one line so far, also for a certificate.
- `--with` is for fields that are not secret. A secret is never a word of a command.
- For a network, a server, a database or an email account, Enter at the password means that Vault makes one.
- If a card number, an IBAN, a routing number, a date or a Wi-Fi password looks mistyped, Vault says so and saves it all the same.
- `gc-vault show` tells the last four characters of long numbers, so that you can tell two cards apart.

[What each kind holds](../../docs/ITEM-KINDS.md)

## Moving in from another password manager

```sh
gc-vault import export.json                     # shows what is in it, and asks
gc-vault import export.json --no-folders
```

It reads exports of 1Password, Bitwarden, Vaultwarden, Proton Pass, browsers and others. Use made-up files only. Nothing is stored before you agree, and what is here already is not added again. The file stays where it is, and shows every password to whoever opens it, so delete it afterwards. What came in has a title and no name yet: `gc-vault name TITLE NAME`. An assistant cannot do any of this. [What can be read](../../docs/MOVING-IN.md)

## Secrets without typing them

A project says which secrets it needs. The file holds only their names, so you can share it and put it under version control:

```sh
# vault.env
DB_USER     = shop-database.login
DB_PASSWORD = shop-database
TLS_KEY     = @shop-certificate.private    # the path of a file with it
PORT        = "8080"                       # not secret, so in quotes
```

```sh
gc-vault run -- npm start
```

Vault shows what the program would get, asks once, and starts it. If a name does not exist, nothing starts, and you see everything that is missing.

| You want | How |
| --- | --- |
| One secret, without a file | `gc-vault run --set TOKEN=payment -- ./send.sh` |
| Secrets inside a YAML, JSON, TOML or other file | Write `password: vault://me/shop-database` there, then `gc-vault run --fill compose.yaml -- docker compose -f compose.yaml --project-directory . up` |
| Signing in with SSH, or signing for git | `gc-vault run --ssh deploy -- ssh me@example`. The program can sign with the key and never gets it |

Compared with an ENV file:

| | ENV file | `vault.env` |
| --- | --- | --- |
| Holds the secret | Yes, readable for every program | Never |
| Shared by accident | The secret is out | Only names are out |
| Who gets it | Every program that reads the file | The one program that you start |
| A changed password | Every copy has to be changed | Changed once, in the vault |
| A secret with odd characters | Can break the file | Cannot change what a file means |

A project can come from anybody, so Vault asks before a file gets anything, and never sets a variable that decides which programs run, such as `PATH`. Files for a program exist in memory only and go away with it.

## For assistants

`gc-vault mcp` is a server for the Model Context Protocol. An assistant on this computer starts it itself:

```json
{"mcpServers": {"vault": {"command": "gc-vault", "args": ["mcp"]}}}
```

It works while you have your vault open.

| An assistant | |
| --- | --- |
| may do by itself | List names, titles and everything that is not secret. Of [what is about a person or their money](../../docs/ITEM-KINDS.md#what-they-do), only that it exists. Make passwords, tokens, SSH keys and notes. Use actions that you allowed |
| has to ask you for | Seeing, changing or removing anything that exists. Adding or removing a user |

You answer with `gc-vault requests`. You see what it wants and why it says it does. A yes needs your passphrase and counts once.

**An action** lets it use a secret without seeing it:

```sh
gc-vault action add deploy --about "Puts the shop online" --set TOKEN=payment -- ./deploy.sh
```

You decide the program and its words. The assistant can only start it. It gets what the program prints, with the secrets hidden, also in Base64 and other usual forms. If a program changes a secret in its own way before it prints it, Vault cannot know. Allow only programs that you trust, and that the assistant cannot change: if it can edit `deploy.sh`, it decides what happens with the token.

**Do not let an assistant type in a terminal in which your vault is open.** There it could do what you can do without the passphrase, such as handing a secret to a program that prints it. In a terminal of its own it gets nothing.

## How it is built

- One program keeps the open vaults. `gc-vault unlock` starts it, and it ends by itself. Every other command and the server for assistants ask it over a socket that only you can reach. Other programs of yours cannot read its memory, and a crash leaves no copy of it.
- It knows the terminal from the system, and not from what a program says. An assistant says that it is one, and can only lose rights by that.
- What was done since the vault was opened is in `gc-vault history`, without secrets. It is kept in memory only, because even the names in a vault are private.
- What an item holds is described in [records](../../docs/RECORDS.md) and [password entries](../../docs/PASSWORD-ENTRY.md).

## Tests

```sh
cargo +1.99.1 test --locked
```

They use the real program as a person and as an assistant, with a home of their own, and check what has to be refused. They need `setsid`, `ssh-add` and `ssh-keygen`.

## Limits

- **The passphrase is the only proof.** Whoever can type in your terminal while the vault is open, or can change your programs, can use your secrets.
- A program that got a secret keeps it. It is in the variables of that program, which other programs of yours can read while it runs.
- Locking takes files and SSH keys away from running programs, but not what they already read.
- The apps show everything except passwords only by title so far.
- Linux only. There is no package, nothing is installed, and no AI product was connected yet. The tests speak the protocol themselves.
- The server works on this computer only. [GoreeCloud Mesh](../../docs/INTEGRATIONS.md) does not offer it.
- Users are vaults on this computer. They are not accounts, and share nothing yet.
