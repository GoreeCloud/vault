# SPDX-License-Identifier: GPL-3.0-only
"""The check of the documents finds what it should, in a made-up repository."""
import pathlib
import subprocess
import tempfile
import unittest

import check_docs

CONTROLS = "| Internal revision | rev.{} |\n| Last edited | {} |\n"
GOOD = "# Title\n\n" + CONTROLS.format(1, "2026-12-23T07:00:00-06:00")


class Documents(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = pathlib.Path(folder.name).resolve()
        before = check_docs.ROOT
        self.addCleanup(setattr, check_docs, "ROOT", before)
        check_docs.ROOT = self.root
        self.git("init", "-q")
        (self.root / "docs").mkdir()
        for name in check_docs.REQUIRED:
            self.write(f"docs/{name}.md", GOOD)

    def git(self, *words):
        subprocess.run(["git", "-C", self.root, "-c", "user.name=x", "-c", "user.email=x@example.invalid", *words], check=True)

    def write(self, name, text):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def problems(self, base=None):
        return check_docs.check(base)[1]

    def test_good_documents_pass(self):
        self.write("a.md", GOOD + "[b](docs/ROADMAP.md) [c](docs/PLANNED%20FEATURES.md#title) [d](#two-words) [e](https://example.invalid/x)\n\n## Two words\n")
        self.assertEqual(self.problems(), [])

    def test_a_missing_document_is_found(self):
        (self.root / "docs/ROADMAP.md").unlink()
        self.assertEqual(self.problems(), ["docs/ROADMAP.md is missing"])

    def test_links_that_lead_nowhere_are_found(self):
        for link in ("no.md", "docs/ROADMAP.md#nothing", "#nothing", "../outside", "..", "docs/roadmap.md"):
            with self.subTest(link):
                self.write("a.md", GOOD + f"[x]({link})\n")
                self.assertEqual(len(self.problems()), 1)

    def test_code_is_not_a_link_or_a_heading(self):
        self.write("a.md", GOOD + "`[x](no.md)`\n\n```sh\n[y](no.md)\n# not a heading\n```\n")
        self.assertEqual(self.problems(), [])
        self.write("a.md", GOOD + "[x](#not-a-heading)\n\n```sh\n# not a heading\n```\n")
        self.assertEqual(len(self.problems()), 1)

    def test_headings_are_named_as_on_github(self):
        text = "## `code` and [a link](x.md)!\n## Same\n## Same\n## Dash \u2014 day, 1\n"
        names = ["code-and-a-link", "same", "same-1", "dash--day-1"]
        self.assertEqual(list(check_docs.anchors(text)), names)

    def test_missing_or_odd_controls_are_found(self):
        for text in ("# Title\n", CONTROLS.format(0, "2026-12-23T07:00:00-06:00"), CONTROLS.format(1, "2026-12-23T07:00:00"), CONTROLS.format(1, "today"), GOOD + GOOD):
            with self.subTest(text):
                self.write("a.md", text)
                self.assertEqual(len(self.problems()), 1)

    def test_imported_documents_are_left_alone(self):
        self.write("engines/x/README.md", "[x](no.md)\n")
        self.assertEqual(self.problems(), [])

    def test_a_change_needs_a_new_revision_and_time(self):
        self.write("a.md", GOOD)
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "x")
        self.assertEqual(self.problems("HEAD"), [])
        later = "2026-12-23T08:00:00-06:00"
        for revision, when, wrong in ((1, "2026-12-23T07:00:00-06:00", 1), (2, "2026-12-23T07:00:00-06:00", 1), (1, later, 1), (2, later, 0)):
            with self.subTest((revision, when)):
                self.write("a.md", "# New\n\n" + CONTROLS.format(revision, when))
                self.assertEqual(len(self.problems("HEAD")), wrong)


if __name__ == "__main__":
    unittest.main()
