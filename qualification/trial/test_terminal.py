# SPDX-License-Identifier: GPL-3.0-only
"""Runs the real program in a pseudo-terminal. Usage: test_terminal.py <program>

Checks what the scripted tests cannot: that typed passphrases stay invisible,
that recovery keys and the counter's warning are visible, and that the files on
disk hold no secrets.
"""
import os
import pathlib
import pty
import re
import select
import subprocess
import sys
import tempfile
import time

PROGRAM = os.path.abspath(sys.argv[1])
PASSPHRASE = "made up phrase one"
KEY = re.compile(r"(?:[0-9A-Z]{4}-){7}[0-9A-Z]{4}")


class Visit:
    def __init__(self, folder):
        self.child, self.terminal = pty.fork()
        if self.child == 0:
            os.execv(PROGRAM, [PROGRAM, str(folder)])
        self.seen = ""

    def wait_for(self, text, limit=60):
        """Everything shown up to `text`, which must be new."""
        end = time.monotonic() + limit
        while text not in self.seen:
            assert time.monotonic() < end, f"no {text!r} in {self.seen!r}"
            if select.select([self.terminal], [], [], 0.2)[0]:
                self.seen += os.read(self.terminal, 4096).decode()
        before, _, self.seen = self.seen.partition(text)
        return before

    def answer(self, prompt, text):
        shown = self.wait_for(prompt)
        time.sleep(0.2)  # let the program switch echo off first
        os.write(self.terminal, text.encode() + b"\n")
        return shown

    def finish(self):
        shown = self.wait_for("Goodbye.")
        _, status = os.waitpid(self.child, 0)
        os.close(self.terminal)
        assert os.waitstatus_to_exitcode(status) == 0
        return shown


with tempfile.TemporaryDirectory() as scratch:
    folder = pathlib.Path(scratch, "trial")
    visit = Visit(folder)
    shown = visit.answer("(empty to stop): ", PASSPHRASE)
    shown += visit.answer("again: ", PASSPHRASE)
    shown += visit.wait_for("Type it back")
    key = KEY.search(shown)[0]
    shown += visit.answer(": ", key)
    echoed = visit.answer("Number: ", "1")
    assert key in echoed, "a recovery key is easier to type when visible"
    shown += echoed + visit.answer("Passphrase: ", PASSPHRASE)
    shown += visit.answer("Number: ", "2")
    assert "WARNING" not in shown
    for _ in range(6):
        shown += visit.answer("Number: ", "2")
    shown += visit.answer("Number: ", "7")
    shown += visit.answer("Number: ", "4") + visit.finish()
    assert "Added item 7." in shown
    assert "WARNING: the counter can save only 4 more changes." in shown
    assert PASSPHRASE not in shown, "a passphrase was shown"

    files = [path for path in folder.rglob("*") if path.is_file()]
    assert {path.name for path in files} == {"TEST-ONLY.txt", "chamber.db", "counter.txt", "lock"}
    for path in files:
        for secret in (PASSPHRASE, key, "Made-up item"):
            assert secret.encode() not in path.read_bytes(), path
        assert path.name in ("counter.txt", "lock") or path.stat().st_mode & 0o077 == 0, path
    assert folder.stat().st_mode & 0o077 == 0

    piped = subprocess.run([PROGRAM, str(folder)], input=b"4\n", capture_output=True)
    assert piped.returncode == 2 and b"terminal" in piped.stderr
    usage = subprocess.run([PROGRAM], stdin=subprocess.DEVNULL, capture_output=True)
    assert usage.returncode == 2 and b"Usage" in usage.stderr
print("terminal test passed")
