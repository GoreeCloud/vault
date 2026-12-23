// SPDX-License-Identifier: GPL-3.0-only
//! The same exchange over Open Sync's PostgreSQL storage, in one disposable
//! database that this test restarts and rolls back. Run by `test-postgres.sh`.
#![cfg(feature = "postgres")]

mod support;

use goreecloud_vault_catalog::RecordKind;
use goreecloud_vault_chamber::live::Moved;
use goreecloud_vault_exchange::Trouble;
use open_sync_postgres::{Config, PostgresBackend};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use support::*;

struct Database {
    cid: String,
    socket: PathBuf,
}

impl Database {
    fn new() -> Self {
        let cid = std::env::var("VAULT_EXCHANGE_CID").expect("run test-postgres.sh");
        assert!(cid.len() == 64 && cid.bytes().all(|b| b.is_ascii_hexdigit()));
        let socket = std::env::var_os("VAULT_EXCHANGE_SOCKET").unwrap().into();
        let database = Self { cid, socket };
        let name = docker(&["inspect", "-f", "{{.Name}}", &database.cid], "");
        assert!(name.starts_with("/vault-exchange-"), "not a fixture");
        for name in NAMES {
            database.sql(&format!(
                "INSERT INTO open_sync.scopes(account,app,profile,collection)
                 VALUES ('family','vault','chamber-7','copies') ON CONFLICT DO NOTHING;
                 INSERT INTO open_sync.grants(scope_id,device)
                 SELECT id,'{name}' FROM open_sync.scopes;"
            ));
        }
        database
    }

    fn sql(&self, text: &str) -> String {
        let psql = ["exec", "-i", &self.cid, "psql", "-X", "-qAt"];
        let more = [
            "-v",
            "ON_ERROR_STOP=1",
            "-U",
            "postgres",
            "-d",
            "opensync_fixture",
        ];
        docker(&[&psql[..], &more].concat(), text)
    }

    /// The recovery authority opens the database at this epoch, and no other.
    fn server(&self, epoch: u64) -> Server<PostgresBackend> {
        self.sql(&format!(
            "SET ROLE open_sync_recovery;
             SELECT open_sync.advance_recovery_epoch('{INSTANCE}',{epoch});"
        ));
        let limit = Duration::from_secs(10);
        let login = "open_sync_native";
        let config = Config::new(&self.socket, 5432, "opensync_fixture", login, limit);
        Server::new(PostgresBackend::connect(config.unwrap()).unwrap(), epoch)
    }

    fn restart(&self) {
        docker(&["restart", "-t", "1", &self.cid], "");
        let limit = Instant::now() + Duration::from_secs(30);
        let ready = ["exec", &self.cid, "pg_isready", "-q", "-U", "postgres"];
        while !Command::new("docker")
            .args(ready)
            .status()
            .unwrap()
            .success()
        {
            assert!(Instant::now() < limit, "the database did not come back");
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

fn docker(arguments: &[&str], input: &str) -> String {
    let mut child = Command::new("docker")
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let input = input.to_owned();
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let out = child.wait_with_output().unwrap();
    writer.join().unwrap().unwrap();
    assert!(out.status.success(), "docker {arguments:?}");
    String::from_utf8(out.stdout).unwrap().trim().into()
}

#[test]
#[ignore = "needs the disposable database of test-postgres.sh"]
fn copies_survive_a_real_database_that_restarts_and_goes_back_in_time() {
    let database = Database::new();
    let mut server = database.server(1);
    let (mut devices, bank) = family::<3>();
    devices[1].add("mail");
    settle(&mut devices, &mut server);
    assert_eq!(devices[2].texts(), ["bank", "mail"]);

    // The connection breaks. The same gateway finds its way back.
    devices[0].add("before the restart");
    devices[0].sync(&mut server);
    database.restart();
    devices[1].add("after the restart");
    settle(&mut devices, &mut server);
    assert_eq!(devices[2].texts().len(), 4);

    // More changes than Open Sync once kept, and only the newest are still there.
    for n in 1..=2_100 {
        devices[0].replace(bank, &format!("change {n}"));
        devices[0].sync(&mut server);
    }
    devices[0].replace(bank, "bank");
    settle(&mut devices, &mut server);
    assert!(devices[2].texts().contains(&"bank".into()));
    let found = database.sql("SELECT count(*), max(cursor) > 2100 FROM open_sync.events;");
    assert_eq!(found, "6|t", "two places for each of three devices");

    // More than one step can store, twice, so that both places are used.
    let backup = [
        "exec",
        &database.cid,
        "pg_dump",
        "-U",
        "postgres",
        "-n",
        "open_sync",
        "--clean",
        "--if-exists",
        "opensync_fixture",
    ];
    let backup = docker(&backup, "");
    let big = "x".repeat(65_000);
    let live = devices[0].live();
    live.change(|draft| {
        for _ in 0..70 {
            draft.add_record(RecordKind::SecureNote, big.clone().into_bytes().into())?;
        }
        Ok(())
    })
    .unwrap();
    settle(&mut devices, &mut server);
    devices[0].replace(bank, "bank, changed");
    settle(&mut devices, &mut server);
    assert_eq!(devices[2].texts().len(), 74);

    // Nothing readable is in there.
    let found = database.sql(
        "SELECT count(*) FILTER (WHERE position('bank'::bytea IN payload) > 0
             OR position('xxxx'::bytea IN payload) > 0), count(*) > 200
         FROM open_sync.events;",
    );
    assert_eq!(found, "0|t");

    // An old backup is restored and nobody says so.
    database.sql(&backup);
    devices[2].add("after the silent restore");
    settle(&mut devices, &mut server);
    assert_eq!(devices[0].texts().len(), 75);

    // Again, and this time a recovery is announced. The old gateway is shut out.
    database.sql(&backup);
    let mut newer = database.server(2);
    devices[1].remove(bank);
    assert_eq!(devices[1].exchange(&mut server), Err(Trouble::Unreachable));
    settle(&mut devices, &mut newer);
    assert_eq!(devices[0].texts().len(), 74);

    // A lost device, down to its place in the database.
    devices[0].report_loss(SECOND);
    assert!(devices[0].exchange(&mut newer).unwrap().sent);
    let report = devices[2].exchange(&mut newer).unwrap();
    let moved = devices[2]
        .live()
        .move_to(&report.unknown[0], &phrase(SECOND));
    assert_eq!(moved, Ok(Moved::Done));
    assert!(devices[2].exchange(&mut newer).unwrap().sent);
    database.sql("UPDATE open_sync.grants SET active=false WHERE device='phone';");
    devices[1].add("thief");
    assert_eq!(devices[1].exchange(&mut newer), Err(Trouble::NotAllowed));
    assert!(devices[0].exchange(&mut newer).unwrap().sent);
    assert!(!devices[0].texts().contains(&"thief".into()));
}
