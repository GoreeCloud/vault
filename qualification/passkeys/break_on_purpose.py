# SPDX-License-Identifier: GPL-3.0-only
"""Breaks the passkey library on purpose, once in each way below.

The tests of the library have to notice every one of them. This changes files in
`core/passkeys/src` and puts them back, so use a clean copy of the repository:
`python3 -I -B qualification/passkeys/break_on_purpose.py`
"""

import pathlib
import subprocess
import sys

LIBRARY = pathlib.Path(__file__).resolve().parents[2] / "core/passkeys"
TEST = ["cargo", "+1.99.1", "test", "--locked", "--offline", "--lib"]

# What goes wrong, the file, the right text, the wrong text.
MISTAKES = [
    (
        "always says checked",
        "answer.rs",
        "let checked = if truth.checked { PERSON_CHECKED } else { 0 };",
        "let checked = PERSON_CHECKED;",
    ),
    (
        "hides copies",
        "answer.rs",
        "let copied = if truth.copied { IS_COPIED } else { 0 };",
        "let copied = 0;",
    ),
    (
        "hides that it can be copied",
        "answer.rs",
        "{ CAN_BE_COPIED | copied }",
        "{ copied }",
    ),
    (
        "a new key of the chip is not tried",
        "answer.rs",
        "let (public, _) = device_signs(key, b\"GoreeCloud Vault tries a new key\")?;",
        "let public = VerifyingKey::from_sec1_bytes(&key.public()).map_err(|_| Refusal::Device)?;",
    ),
    (
        "a page without encryption",
        "request.rs",
        "origin.strip_prefix(\"https://\")?",
        "origin.strip_prefix(\"https://\").or(origin.strip_prefix(\"http://\"))?",
    ),
    (
        "any port",
        "request.rs",
        "port.is_none_or(number)",
        "true",
    ),
    (
        "any origin",
        "request.rs",
        "(is_address(address) && ",
        "(",
    ),
    (
        "one device, but can be copied",
        "answer.rs",
        "if bound { 0 } else",
        "if false { 0 } else",
    ),
    (
        "the chip signed something else",
        "answer.rs",
        "let good = public.verify(message, &right);",
        "let good = public.verify(message, &right).or(Ok::<_, Refusal>(()));",
    ),
    (
        "known passkey of another website counts",
        "answer.rs",
        "address == self.address && named(id)",
        "named(id)",
    ),
    (
        "second passkey",
        "answer.rs",
        "named(id)) {\n            true => Err(Refusal::Exists),",
        "named(id)) {\n            true => Ok(()),",
    ),
    (
        "other website not named as such",
        "answer.rs",
        "if address != asked.address {",
        "if false {",
    ),
    (
        "not asked for",
        "answer.rs",
        "    if !asked.wants_id(id) {",
        "    if false {",
    ),
    (
        "wants a foreign address",
        "answer.rs",
        "self.address == passkey.address && ",
        "",
    ),
    (
        "none listed means none",
        "answer.rs",
        "self.wanted.is_empty() || ",
        "",
    ),
    (
        "hash ignored",
        "answer.rs",
        "Self::Hash(hash) => hash,",
        "Self::Hash(_) => [0; 32],",
    ),
    (
        "wrong key",
        "answer.rs",
        "&[0x22, 0x58, 32],\n        y,",
        "&[0x22, 0x58, 32],\n        x,",
    ),
    (
        "hash as text",
        "answer.rs",
        "Self::Hash(_) => String::new()",
        "Self::Hash(hash) => text(&hash)",
    ),
    (
        "an address counts without the dot in front",
        "request.rs",
        "rest.is_empty() || rest.ends_with('.')",
        "true",
    ),
    (
        "page address unchecked",
        "request.rs",
        "is_address(asking)\n        && ",
        "",
    ),
    (
        "no largest size",
        "request.rs",
        "if json.len() > MAX_REQUEST {",
        "if false {",
    ),
    (
        "empty list refused",
        "request.rs",
        "!kinds.is_empty() && ",
        "",
    ),
    (
        "foreign kind of key",
        "request.rs",
        "kind.kind == \"public-key\" && kind.alg",
        "kind.alg",
    ),
    (
        "foreign kind counts",
        "request.rs",
        "known.kind == \"public-key\"",
        "true",
    ),
    (
        "nothing fitting becomes anything",
        "request.rs",
        "if wanted.is_empty() && !named.is_empty() {",
        "if false {",
    ),
    (
        "hidden characters stay",
        "request.rs",
        ".filter(|c| !hidden(*c))",
        "",
    ),
    (
        "empty allowed",
        "request.rs",
        "(1..=longest)",
        "(0..=longest)",
    ),
    (
        "one too long",
        "request.rs",
        "(1..=longest)",
        "(1..=longest + 1)",
    ),
    (
        "wrong word",
        "request.rs",
        "Some(\"required\")",
        "Some(\"preferred\")",
    ),
    (
        "bad key accepted",
        "entry.rs",
        "&& SigningKey::from_slice(&*passkey.key).is_ok()",
        "",
    ),
    (
        "something may follow",
        "entry.rs",
        "rest.is_empty()\n            && ",
        "",
    ),
    (
        "newer is damaged",
        "entry.rs",
        "later if later > VERSION => Err(Unreadable::Newer),",
        "",
    ),
    (
        "address unchecked",
        "entry.rs",
        "&& is_address(&passkey.address)",
        "",
    ),
    (
        "user unchecked",
        "entry.rs",
        "&& (1..=MAX_USER).contains(&passkey.user.len())",
        "",
    ),
    (
        "numbers as address",
        "entry.rs",
        "&& !last.bytes().all(|b| b.is_ascii_digit())",
        "",
    ),
    (
        "top level as address",
        "entry.rs",
        "(text.contains('.') || text == \"localhost\")",
        "true",
    ),
    (
        "empty name",
        "entry.rs",
        "let good = is_name(name) && !name.trim().is_empty();",
        "let good = is_name(name);",
    ),
]


def run():
    return subprocess.run(TEST, cwd=LIBRARY, capture_output=True, text=True)


def main():
    if run().returncode:
        sys.exit("The tests fail before anything was broken.")
    missed = 0
    for what, name, right, wrong in MISTAKES:
        path = LIBRARY / "src" / name
        before = path.read_text()
        if before.count(right) != 1:
            print(f"DOES NOT FIT  {what}")
            missed += 1
            continue
        try:
            path.write_text(before.replace(right, wrong))
            result = run()
        finally:
            path.write_text(before)
        # A mistake that does not even compile proves nothing about the tests.
        noticed = "test result: FAILED" in result.stdout
        print(f"{'noticed' if noticed else 'MISSED '}  {what}", flush=True)
        missed += not noticed
    print(f"{len(MISTAKES)} mistakes, {missed} not noticed")
    sys.exit(missed != 0)


if __name__ == "__main__":
    main()
