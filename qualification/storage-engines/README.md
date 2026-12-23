# Encrypted storage candidates — synthetic comparison

| Document control | Value |
| --- | --- |
| Internal revision | rev.1 |
| Last edited | 2026-12-23T07:12:45-06:00 |
| External edition | Not assigned |

Development qualification only. Not a credential store, and not a dependency of the Vault catalog. Never put real credentials in it. The decision and its evidence are in [storage qualification](../../docs/STORAGE-QUALIFICATION.md#encrypted-storage-comparison--december-22-2026).

| Candidate | What is encrypted |
| --- | --- |
| `page` | Every database page, by SQLCipher 4.21.0 |
| `row` | Each record payload, by XChaCha20-Poly1305 in plain SQLite |
| `whole` | The complete state as one value, by XChaCha20-Poly1305 in plain SQLite |

The same faults are applied to all three: wrong key, changed bytes, a full disk, a stale writer, a killed writer, a replayed file and, for `page` and `whole`, older pages mixed into a newer file. Tests whose names start with `limit_` record a weakness that was observed. If one starts failing, the weakness may have been fixed: review it, do not just delete it.

```sh
cargo +1.99.1 test --locked
cargo +1.99.1 test --release --locked -- --ignored --nocapture measure
```

Building SQLCipher needs a C compiler and OpenSSL development files. The formats here are disposable and carry no compatibility promise.
