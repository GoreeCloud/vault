// SPDX-License-Identifier: GPL-3.0-only
//! Vault for AI assistants: a server for the Model Context Protocol over
//! standard input and output, one JSON message on each line.
//!
//! It has no rights of its own. The keeper gives it those of an assistant, and
//! would give the same to any program that says it is one.

use crate::store::{Item, Kind};
use crate::users::ME;
use crate::wire::{Link, NewField, Reply, Request, Value as Text, Wish};
use crate::{Done, serve};
use goreecloud_vault_app::vault::Secret;
use serde_json::{Map, Value, json};
use std::io::{BufRead, Write};
use std::path::PathBuf;

/// In these versions of the protocol every message says what it needs.
const MODERN: [&str; 1] = ["2026-07-28"];
/// These begin with a greeting. Most programs still speak one of them.
const EARLIER: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const VERSION: &str = "io.modelcontextprotocol/protocolVersion";
const CLIENT: &str = "io.modelcontextprotocol/clientInfo";
const CAPABILITIES: &str = "io.modelcontextprotocol/clientCapabilities";
const SERVER: &str = "io.modelcontextprotocol/serverInfo";
/// The number of an error, its text and what else there is to say.
type Refused = (i32, String, Value);
const LOCKED: &str =
    "The vault is locked. Only the owner can open it, in a terminal: gc-vault unlock";

const ABOUT: &str = "GoreeCloud Vault keeps the owner's passwords, keys, tokens and notes. \
You can see what there is, make new things, and use the actions that the owner allowed. \
You never need a secret itself for that. To see, change or remove something that exists, ask with vault_ask, \
say why, and tell the owner to answer with: gc-vault requests. Then look with vault_answer. \
In files and commands, write the name of a secret, such as vault://me/shop-database, and never its value: \
gc-vault run puts the values in when the owner starts a program. This is a preview for made-up data only.";

fn tool(name: &str, about: &str, properties: Value, required: &[&str], hints: Value) -> Value {
    json!({
        "name": name,
        "description": about,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false,
        },
        "annotations": hints,
    })
}

fn tools() -> Value {
    let user = json!({"type": "string", "description": "Whose vault. Without it, the owner's."});
    let item =
        json!({"type": "string", "description": "The name of the item, such as shop-database."});
    let looks = json!({"readOnlyHint": true, "openWorldHint": false});
    let adds = json!({"readOnlyHint": false, "destructiveHint": false, "openWorldHint": false});
    let uses = json!({"readOnlyHint": false, "destructiveHint": true, "openWorldHint": true});
    json!([
        tool(
            "vault_list",
            "List what is in the vault: names, kinds and everything that is not secret. Also lists the users, and the actions that you may use.",
            json!({"search": {"type": "string", "description": "Only what has this in its name or title."}, "user": user}),
            &[],
            looks.clone(),
        ),
        tool(
            "vault_make",
            "Save something new. Vault makes the password, token or SSH key itself and does not show it. An SSH key returns its public part. A note needs text. Of what is about a person or their money, such as a card, you can never read anything back.",
            json!({
                "kind": {"type": "string", "enum": Kind::ALL.map(|kind| kind.facts().word)},
                "name": {"type": "string", "description": "Small letters, digits and dashes. It can never be given to anything else later."},
                "title": {"type": "string", "description": "What a person reads."},
                "text": {"type": "string", "description": "For a note: what it says."},
                "login": {"type": "string"},
                "site": {"type": "string"},
                "length": {"type": "integer", "minimum": 12, "maximum": 40, "description": "For a password. Usually 20."},
                "fields": {"type": "object", "additionalProperties": {"type": "string"}, "description": "More fields, such as {\"network\": \"Home\"} for wifi. The result says which ones Vault keeps secret."},
                "user": user,
            }),
            &["kind", "name"],
            adds,
        ),
        tool(
            "vault_use",
            "Start an action that the owner allowed. It can use secrets; you get what it prints without them.",
            json!({"action": {"type": "string", "description": "Its name, from vault_list."}, "user": user}),
            &["action"],
            uses.clone(),
        ),
        tool(
            "vault_ask",
            "Ask the owner to let you see, change or remove something that exists, or to add or remove a user. Returns the number of the question, which is good for ten minutes and only as long as this server runs. The owner answers in a terminal with: gc-vault requests",
            json!({
                "want": {"type": "string", "enum": ["see", "change", "remove", "add-user", "remove-user"]},
                "item": item,
                "field": {"type": "string", "description": "Which field of the item. Without it, the secret that the item is for."},
                "text": {"type": "string", "description": "For change: the new text. Without it, Vault makes a new secret."},
                "name": {"type": "string", "description": "For add-user and remove-user."},
                "reason": {"type": "string", "description": "Why. The owner reads this."},
                "user": user,
            }),
            &["want", "reason"],
            uses,
        ),
        tool(
            "vault_answer",
            "Look what the owner answered. A secret that you may see is given once.",
            json!({"question": {"type": "integer", "description": "The number from vault_ask."}}),
            &["question"],
            looks,
        ),
    ])
}

struct Asked<'a>(&'a Map<String, Value>);

impl Asked<'_> {
    fn text(&self, name: &str) -> Option<&str> {
        self.0.get(name)?.as_str()
    }

    fn need(&self, name: &str) -> Done<&str> {
        self.text(name).ok_or(format!("{name} is missing."))
    }

    fn user(&self) -> String {
        self.text("user").unwrap_or(ME).to_owned()
    }
}

fn shown(item: &Item) -> Value {
    let (mut open, mut secret) = (Map::new(), Vec::new());
    for field in &item.fields {
        match &field.text {
            Some(text) if text.is_empty() => {}
            Some(text) => drop(open.insert(field.label.clone(), text.clone().into())),
            None => secret.push(field.label.clone()),
        }
    }
    json!({
        "name": item.name,
        "title": item.title,
        "kind": item.kind.facts().word,
        "fields": open,
        "secret_fields": secret,
    })
}

struct Assistant {
    runtime: PathBuf,
    name: String,
    link: Option<Link>,
}

impl Assistant {
    fn link(&mut self) -> Done<&mut Link> {
        if self.link.is_none() {
            let mut link = Link::to(&serve::socket(&self.runtime))?.ok_or(LOCKED)?;
            link.ask(&Request::Hello {
                assistant: self.name.clone(),
            })?;
            self.link = Some(link);
        }
        self.link.as_mut().ok_or(LOCKED.into())
    }

    fn ask(&mut self, request: &Request) -> Done<Reply> {
        // The keeper ends with the last open vault. Then there may be a new one.
        if !matches!(
            self.link()?.ask(&Request::Status {}),
            Ok(Reply::Status { .. })
        ) {
            self.link = None;
        }
        self.link()?.ask(request)
    }

    fn call(&mut self, tool: &str, asked: &Asked) -> Done<String> {
        let user = asked.user();
        match tool {
            "vault_list" => self.list(user, asked.text("search")),
            "vault_make" => self.make(user, asked),
            "vault_use" => {
                let name = asked.need("action")?.to_owned();
                match self.ask(&Request::Perform { user, name })? {
                    Reply::Output { text, code } => {
                        let end = match code {
                            Some(0) => "It worked.".into(),
                            Some(code) => format!("It ended with the number {code}."),
                            None => "It was stopped.".to_owned(),
                        };
                        Ok(format!("{end}\n{text}"))
                    }
                    _ => Err("Vault gave an unexpected answer.".into()),
                }
            }
            "vault_ask" => self.wish(user, asked),
            "vault_answer" => {
                let id = asked.0.get("question").and_then(Value::as_u64);
                let id = id.and_then(|id| u32::try_from(id).ok());
                let id = id.ok_or("question is missing.")?;
                Ok(match self.ask(&Request::Outcome { id })? {
                    Reply::Undecided {} => {
                        "The owner has not answered yet. They answer with: gc-vault requests".into()
                    }
                    Reply::Secret { text } => text.to_string(),
                    Reply::Done { text } => text,
                    _ => return Err("Vault gave an unexpected answer.".into()),
                })
            }
            _ => Err("There is no such tool.".into()),
        }
    }

    fn list(&mut self, user: String, search: Option<&str>) -> Done<String> {
        let items = self.ask(&Request::List { user: user.clone() })?;
        let actions = self.ask(&Request::Actions { user })?;
        let (Reply::Items { items }, Reply::Actions { actions }) = (items, actions) else {
            return Err("Vault gave an unexpected answer.".into());
        };
        let search = search.unwrap_or_default().to_lowercase();
        let fits = |item: &&Item| {
            let name = item.name.as_deref().unwrap_or_default();
            name.contains(&search) || item.title.to_lowercase().contains(&search)
        };
        let items: Vec<_> = items.iter().filter(fits).map(shown).collect();
        let actions: Vec<_> = actions
            .iter()
            .map(|action| json!({"name": action.name, "about": action.about}))
            .collect();
        let users = crate::users::Users::here()?.list();
        let all = json!({"items": items, "actions": actions, "users": users});
        serde_json::to_string_pretty(&all).map_err(|error| error.to_string())
    }

    fn make(&mut self, user: String, asked: &Asked) -> Done<String> {
        let kind = Kind::of_word(asked.need("kind")?).ok_or("There is no such kind.")?;
        let given = |label: &str, text: &str, secret| NewField {
            label: label.into(),
            value: Text::Given(Secret::new(text.into())),
            secret,
        };
        let mut fields = Vec::new();
        for label in ["login", "site"] {
            if let Some(text) = asked.text(label) {
                fields.push(given(label, text, false));
            }
        }
        match kind {
            Kind::Password => {
                let length = asked.0.get("length").and_then(Value::as_u64).unwrap_or(20);
                fields.push(NewField {
                    label: "password".into(),
                    value: Text::Password {
                        length: usize::try_from(length).unwrap_or(20),
                        symbols: true,
                    },
                    secret: true,
                });
            }
            Kind::Token => fields.push(NewField {
                label: "token".into(),
                value: Text::Token,
                secret: true,
            }),
            Kind::Note => fields.push(given("text", asked.need("text")?, true)),
            _ => {}
        }
        if let Some(more) = asked.0.get("fields").and_then(Value::as_object) {
            for (label, text) in more {
                let text = text.as_str().ok_or("Every field has to be a text.")?;
                fields.push(given(label, text, false));
            }
        }
        // Of a network or a server, too, Vault makes the password itself.
        if kind.facts().main == Some("password") && fields.iter().all(|f| f.label != "password") {
            fields.push(NewField {
                label: "password".into(),
                value: Text::Password {
                    length: 20,
                    symbols: false,
                },
                secret: true,
            });
        }
        let request = Request::Add {
            user,
            kind,
            name: asked.need("name")?.into(),
            title: asked.text("title").unwrap_or_default().into(),
            fields,
        };
        match self.ask(&request)? {
            Reply::Done { text } => Ok(text),
            _ => Err("Vault gave an unexpected answer.".into()),
        }
    }

    fn wish(&mut self, user: String, asked: &Asked) -> Done<String> {
        let item = || asked.need("item").map(str::to_owned);
        let name = || asked.need("name").map(str::to_owned);
        let field = asked.text("field").map(str::to_owned);
        let wish = match asked.need("want")? {
            "see" => Wish::See {
                item: item()?,
                field,
            },
            "change" => {
                let item = item()?;
                let look = Request::Look {
                    user: user.clone(),
                    item: item.clone(),
                };
                let Reply::Item { item: now } = self.ask(&look)? else {
                    return Err("Vault gave an unexpected answer.".into());
                };
                let secrets = |f: &&crate::store::Seen| f.text.is_none() && f.label != "note";
                let mut secrets = now.fields.iter().filter(secrets);
                let label = match (field, secrets.next(), secrets.next()) {
                    (Some(field), ..) => field,
                    (None, Some(only), None) => only.label.clone(),
                    _ => return Err("Say which field you mean.".into()),
                };
                let value = match (asked.text("text"), now.kind) {
                    (Some(text), _) => Text::Given(Secret::new(text.into())),
                    (None, Kind::Password) => Text::Password {
                        length: 20,
                        symbols: true,
                    },
                    (None, Kind::SshKey | Kind::Note) => return Err("text is missing.".into()),
                    (None, _) => Text::Token,
                };
                // An open field stays open. Something new could be a secret.
                let open = now
                    .fields
                    .iter()
                    .any(|f| f.label == label && f.text.is_some());
                Wish::Set {
                    item,
                    new: NewField {
                        label,
                        value,
                        secret: !open,
                    },
                }
            }
            "remove" => Wish::Remove { item: item()? },
            "add-user" => Wish::AddUser { name: name()? },
            "remove-user" => Wish::RemoveUser { name: name()? },
            _ => return Err("There is no such wish.".into()),
        };
        let reason = asked.need("reason")?.to_owned();
        match self.ask(&Request::Ask { user, wish, reason })? {
            Reply::Asked { id } => Ok(format!(
                "This is question {id}. Tell the owner to answer it in a terminal with: gc-vault requests. Then use vault_answer with {id}. After ten minutes without an answer it is dropped."
            )),
            _ => Err("Vault gave an unexpected answer.".into()),
        }
    }

    /// The name that the program gives itself. It is only shown to a person.
    fn called(&mut self, client: Option<&Value>) {
        let name = client.and_then(|client| client.get("name")?.as_str());
        if let Some(name) = name {
            self.name = name.to_owned();
        }
    }

    /// `None` needs no answer.
    fn message(&mut self, message: &Value) -> Option<Result<Value, Refused>> {
        let method = message.get("method")?.as_str()?;
        // Without an id nobody waits for an answer.
        message.get("id")?;
        let nothing = Map::new();
        let given = message.get("params").and_then(Value::as_object);
        let given = given.unwrap_or(&nothing);
        let about = given.get("_meta").and_then(Value::as_object);
        let Some(about) = about.filter(|about| about.contains_key(VERSION)) else {
            return Some(self.earlier(method, given));
        };
        Some(self.modern(method, given, about))
    }

    fn modern(
        &mut self,
        method: &str,
        given: &Map<String, Value>,
        about: &Map<String, Value>,
    ) -> Result<Value, Refused> {
        let version = about.get(VERSION).and_then(Value::as_str);
        if !version.is_some_and(|version| MODERN.contains(&version)) {
            let data = json!({"supported": MODERN, "requested": about.get(VERSION)});
            return Err((-32022, "Unsupported protocol version".into(), data));
        }
        if !about.get(CAPABILITIES).is_some_and(Value::is_object) {
            let why = format!("Invalid params: _meta needs {CAPABILITIES}");
            return Err((-32602, why, Value::Null));
        }
        self.called(about.get(CLIENT));
        let mut result = match method {
            "server/discover" => json!({
                "supportedVersions": MODERN,
                "capabilities": {"tools": {}},
                "instructions": ABOUT,
            }),
            method => self.shared(method, given)?,
        };
        if method != "tools/call" {
            // The same for everybody, and as long as this program runs.
            result["ttlMs"] = json!(3_600_000);
            result["cacheScope"] = json!("public");
        }
        result["resultType"] = json!("complete");
        result["_meta"] = json!({SERVER: itself()});
        Ok(result)
    }

    fn earlier(&mut self, method: &str, given: &Map<String, Value>) -> Result<Value, Refused> {
        match method {
            "initialize" => {
                self.called(given.get("clientInfo"));
                let wanted = given.get("protocolVersion").and_then(Value::as_str);
                let version = wanted.filter(|version| EARLIER.contains(version));
                Ok(json!({
                    "protocolVersion": version.unwrap_or(EARLIER[0]),
                    "capabilities": {"tools": {}},
                    "serverInfo": itself(),
                    "instructions": ABOUT,
                }))
            }
            "ping" => Ok(json!({})),
            "server/discover" => {
                let why = format!("Invalid params: _meta needs {VERSION}");
                Err((-32602, why, Value::Null))
            }
            method => self.shared(method, given),
        }
    }

    fn shared(&mut self, method: &str, given: &Map<String, Value>) -> Result<Value, Refused> {
        match method {
            "tools/list" => Ok(json!({"tools": tools()})),
            "tools/call" => {
                let tool = given
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let known = tools();
                let known = known.as_array().into_iter().flatten();
                if !known.into_iter().any(|known| known["name"] == tool) {
                    return Err((-32602, "Unknown tool".into(), Value::Null));
                }
                let nothing = Map::new();
                let words = given.get("arguments").and_then(Value::as_object);
                let done = self.call(tool, &Asked(words.unwrap_or(&nothing)));
                let failed = done.is_err();
                let text = done.unwrap_or_else(|why| why);
                Ok(json!({"content": [{"type": "text", "text": text}], "isError": failed}))
            }
            _ => Err((-32601, "Method not found".into(), Value::Null)),
        }
    }
}

fn itself() -> Value {
    json!({
        "name": "goreecloud-vault",
        "title": "GoreeCloud Vault (preview)",
        "version": env!("CARGO_PKG_VERSION"),
    })
}

pub fn run(runtime: PathBuf) -> Done<()> {
    let mut assistant = Assistant {
        runtime,
        name: "An assistant".into(),
        link: None,
    };
    let stopped = |_| "The assistant is gone.".to_owned();
    for line in std::io::stdin().lock().lines() {
        let line = line.map_err(stopped)?;
        if line.trim().is_empty() {
            continue;
        }
        let answer = match serde_json::from_str::<Value>(&line) {
            Ok(message) => {
                let id = message.get("id").cloned().unwrap_or(Value::Null);
                match assistant.message(&message) {
                    None => continue,
                    Some(Ok(result)) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
                    Some(Err((code, text, data))) => {
                        let mut error = json!({"code": code, "message": text});
                        if !data.is_null() {
                            error["data"] = data;
                        }
                        json!({"jsonrpc": "2.0", "id": id, "error": error})
                    }
                }
            }
            Err(_) => {
                json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "Parse error"}})
            }
        };
        let mut out = std::io::stdout().lock();
        let sent = writeln!(out, "{answer}").and_then(|()| out.flush());
        sent.map_err(stopped)?;
    }
    Ok(())
}
