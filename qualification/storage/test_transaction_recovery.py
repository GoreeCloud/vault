# SPDX-License-Identifier: GPL-3.0-only
"""Disposable SQLite transaction tests. Synthetic integers only, no secret store."""
import contextlib
import pathlib
import sqlite3
import subprocess
import sys
import tempfile
import unittest

class TransactionRecoveryTests(unittest.TestCase):
    def setUp(self):
        self.scratch = tempfile.TemporaryDirectory(prefix="vault-synthetic-")
        self.addCleanup(self.scratch.cleanup)
        self.path = pathlib.Path(self.scratch.name) / "fixture.sqlite"
        with contextlib.closing(self.connect()) as db:
            db.execute("CREATE TABLE revision (value INTEGER NOT NULL)")
            db.execute("CREATE TABLE sample (id INTEGER PRIMARY KEY, retired INTEGER NOT NULL CHECK(retired IN (0,1)))")
            db.execute("INSERT INTO revision VALUES (1)")
            db.execute("INSERT INTO sample VALUES (1,0)")
            db.commit()

    def connect(self):
        db = sqlite3.connect(self.path, timeout=0.1)
        db.execute("PRAGMA synchronous=FULL")
        return db

    def state(self):
        with contextlib.closing(self.connect()) as db:
            self.assertEqual(db.execute("PRAGMA integrity_check").fetchone(), ("ok",))
            return (db.execute("SELECT value FROM revision").fetchone(),
                    db.execute("SELECT id, retired FROM sample ORDER BY id").fetchall())

    def test_commit_and_reopen(self):
        with contextlib.closing(self.connect()) as db:
            with db:
                db.execute("UPDATE sample SET retired=1 WHERE id=1")
                db.execute("UPDATE revision SET value=2")
        self.assertEqual(self.state(), ((2,), [(1,1)]))

    def test_constraint_failure_rolls_back_both_changes(self):
        with contextlib.closing(self.connect()) as db:
            with self.assertRaises(sqlite3.IntegrityError):
                with db:
                    db.execute("UPDATE revision SET value=2")
                    db.execute("INSERT INTO sample VALUES (2,9)")
        self.assertEqual(self.state(), ((1,), [(1,0)]))

    def test_close_without_commit(self):
        with contextlib.closing(self.connect()) as db:
            db.execute("UPDATE revision SET value=2")
            db.execute("UPDATE sample SET retired=1")
        self.assertEqual(self.state(), ((1,), [(1,0)]))

    def test_abrupt_child_exit_rolls_back_uncommitted_fixture(self):
        # The only process terminated is a disposable test child.
        source = "import os,sqlite3,sys; d=sqlite3.connect(sys.argv[1]); d.execute('UPDATE revision SET value=2'); d.execute('UPDATE sample SET retired=1'); os._exit(17)"
        result = subprocess.run([sys.executable, "-I", "-B", "-c", source, str(self.path)], capture_output=True, timeout=5, check=False)
        self.assertEqual(result.returncode, 17)
        self.assertEqual(self.state(), ((1,), [(1,0)]))

    def test_competing_writer_refused_without_partial_commit(self):
        with contextlib.closing(self.connect()) as first, contextlib.closing(self.connect()) as second:
            first.execute("BEGIN IMMEDIATE")
            first.execute("UPDATE sample SET retired=1")
            with self.assertRaises(sqlite3.OperationalError):
                second.execute("UPDATE revision SET value=9")
            second.rollback()
            first.execute("UPDATE revision SET value=2")
            first.commit()
        self.assertEqual(self.state(), ((2,), [(1,1)]))

    def test_committed_child_exit_preserves_both_changes(self):
        source = "import os,sqlite3,sys; d=sqlite3.connect(sys.argv[1]); d.execute('UPDATE revision SET value=2'); d.execute('UPDATE sample SET retired=1'); d.commit(); os._exit(18)"
        result = subprocess.run([sys.executable, "-I", "-B", "-c", source, str(self.path)], capture_output=True, timeout=5, check=False)
        self.assertEqual(result.returncode, 18)
        self.assertEqual(self.state(), ((2,), [(1,1)]))

    def enable_wal(self):
        with contextlib.closing(self.connect()) as db:
            self.assertEqual(db.execute("PRAGMA journal_mode=WAL").fetchone(), ("wal",))

    def assert_state(self, db, expected):
        self.assertEqual(db.execute("PRAGMA integrity_check").fetchone(), ("ok",))
        self.assertEqual(
            (db.execute("SELECT value FROM revision").fetchone(),
             db.execute("SELECT id, retired FROM sample ORDER BY id").fetchall()),
            expected,
        )

    def test_wal_reader_keeps_consistent_snapshot(self):
        self.enable_wal()
        with contextlib.closing(self.connect()) as reader, contextlib.closing(self.connect()) as writer:
            reader.execute("BEGIN")
            self.assert_state(reader, ((1,), [(1, 0)]))
            with writer:
                writer.execute("UPDATE sample SET retired=1 WHERE id=1")
                writer.execute("UPDATE revision SET value=2")
            self.assert_state(reader, ((1,), [(1, 0)]))
            reader.rollback()
            self.assert_state(reader, ((2,), [(1, 1)]))

    def test_wal_rollback_is_invisible_to_independent_reader(self):
        self.enable_wal()
        with contextlib.closing(self.connect()) as writer, contextlib.closing(self.connect()) as reader:
            writer.execute("BEGIN IMMEDIATE")
            writer.execute("UPDATE sample SET retired=1 WHERE id=1")
            writer.execute("UPDATE revision SET value=2")
            self.assert_state(reader, ((1,), [(1, 0)]))
            writer.rollback()
            self.assert_state(reader, ((1,), [(1, 0)]))
        self.assertEqual(self.state(), ((1,), [(1, 0)]))

    def test_online_snapshot_captures_committed_wal_state(self):
        self.enable_wal()
        with contextlib.closing(self.connect()) as writer, contextlib.closing(self.connect()) as source, contextlib.closing(sqlite3.connect(":memory:")) as snapshot:
            # Keep the WAL state available without relying on a file copy.
            writer.execute("PRAGMA wal_autocheckpoint=0")
            with writer:
                writer.execute("UPDATE sample SET retired=1 WHERE id=1")
                writer.execute("UPDATE revision SET value=2")
            self.assertTrue(pathlib.Path(str(self.path) + "-wal").is_file())
            source.backup(snapshot)
            self.assert_state(snapshot, ((2,), [(1, 1)]))
            with writer:
                writer.execute("INSERT INTO sample VALUES (2,0)")
                writer.execute("UPDATE revision SET value=3")
            self.assert_state(snapshot, ((2,), [(1, 1)]))
            self.assert_state(source, ((3,), [(1, 1), (2, 0)]))

    def test_online_snapshot_excludes_uncommitted_wal_changes(self):
        self.enable_wal()
        with contextlib.closing(self.connect()) as writer, contextlib.closing(self.connect()) as source, contextlib.closing(sqlite3.connect(":memory:")) as snapshot:
            writer.execute("BEGIN IMMEDIATE")
            writer.execute("UPDATE sample SET retired=1 WHERE id=1")
            writer.execute("UPDATE revision SET value=2")
            source.backup(snapshot)
            self.assert_state(snapshot, ((1,), [(1, 0)]))
            writer.rollback()
            self.assert_state(source, ((1,), [(1, 0)]))

if __name__ == "__main__":
    unittest.main()
