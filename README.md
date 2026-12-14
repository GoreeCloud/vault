# GoreeCloud Vault

**Your credentials. Your devices. Your control.**

GoreeCloud Vault is a local-first credential management product for passwords, passkeys, multifactor authentication, SSH keys, API credentials, other digital secrets and protected personal records. Its source combines selected upstream backend components and original product design.

Current state: development candidate only. This branch contains the tested TOTP engine subset and original in-memory credential metadata catalog, with bounded record and chamber lifecycle, same-chamber relationships, structural validation and chamber-local summaries across 24 metadata kinds. The [generator suite](docs/GENERATORS.md) includes a synthetic-only Python qualification component for passwords, PINs, random secrets and pinned-wordlist passphrases; production integration remains planned. [Credential references and policy review](docs/CREDENTIAL-BROKER.md) now have an offline metadata-only candidate including alias lifetime review, typed reconstruction and relative continuity checks; live credential brokerage remains planned. It is not a usable credential manager or production security product. No credential contents, encrypted storage, passkey provider, autofill, account integration, network service or release is provided. Do not use real credentials.

See [features](docs/FEATURES.md), [roadmap](docs/ROADMAP.md), [objectives](docs/OBJECTIVES.md), [imports](IMPORTS.md), [architecture](ARCHITECTURE.md) and [security](SECURITY.md).

License: original GoreeCloud material is designated GPL-3.0-only, subject to repository admission; retained TOTP-rs material remains MIT. Third-party notice files retain their original terms. No third-party material is relicensed.
