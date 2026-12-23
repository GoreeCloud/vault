# Vault copies through Open Sync

A proposal with made-up data, not a feature. The design, its evidence and its limits are in [docs/OPEN-SYNC-EXCHANGE.md](../../docs/OPEN-SYNC-EXCHANGE.md).

```sh
cargo +1.99.1 test --locked
```

With a real database, on Linux with Docker. This makes one disposable PostgreSQL container without a network and removes it afterwards. The pinned image must be there already.

```sh
cargo +1.99.1 test --locked --features postgres --no-run
./test-postgres.sh
```

`open-sync-core` and `open-sync-postgres` come from [GoreeCloud/open-sync](https://github.com/GoreeCloud/open-sync) at one fixed revision.
