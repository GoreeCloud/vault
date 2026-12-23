# SPDX-License-Identifier: GPL-3.0-only
"""Checks the documents of this repository. Usage: check_docs.py [<revision>]

- the six documents that every GoreeCloud repository has are there;
- every link to a file or to a heading of a document leads somewhere;
- every document of ours has a revision and the time of its last edit;
- with a git revision: a document that changed since then has a higher revision
  and a later time.
"""
import datetime
import pathlib
import re
import subprocess
import sys
import urllib.parse

ROOT = pathlib.Path(__file__).resolve().parents[2]
REQUIRED = ["CHANGELOGS", "IMPLEMENTED FEATURES", "PLANNED FEATURES", "ROADMAP", "COMPETITIVE-OBJECTIVES", "INTEGRATIONS"]
IMPORTED = ("engines/", "licenses/totp-dependencies/", "provenance/")
LINK = re.compile(r"\[[^\]]*\]\(([^()\s]+(?:\([^()\s]*\)[^()\s]*)*)\)")
REVISION = re.compile(r"^\| Internal revision \| rev\.([1-9][0-9]*) \|$", re.M)
EDITED = re.compile(r"^\| Last edited \| (\S+) \|$", re.M)


def git(*words):
    return subprocess.run(["git", "-C", ROOT, *words], check=True, capture_output=True, text=True).stdout


def prose(text):
    """The text without code, where nothing is a link or a heading."""
    return re.sub(r"`[^`\n]*`", "code", re.sub(r"(?ms)^ *```.*?^ *```[^\n]*$", "", text))


def anchors(text):
    """What GitHub calls the headings of a document."""
    found = {}
    for heading in re.findall(r"(?m)^#{1,6} +(.+?) *#*$", re.sub(r"(?ms)^ *```.*?^ *```[^\n]*$", "", text)):
        plain = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", heading).lower()
        name = re.sub(r"[^\w\- ]", "", plain).replace(" ", "-")
        count = found.get(name, 0)
        found[name] = count + 1
        yield f"{name}-{count}" if count else name


def controls(text):
    revision, edited = REVISION.findall(text), EDITED.findall(text)
    if len(revision) != 1 or len(edited) != 1:
        raise ValueError("needs one internal revision and one time of the last edit")
    when = datetime.datetime.fromisoformat(edited[0])
    if when.tzinfo is None:
        raise ValueError("the time of the last edit has no time zone")
    return int(revision[0]), when


def check(base=None):
    problems = [f"docs/{name}.md is missing" for name in REQUIRED if not (ROOT / "docs" / f"{name}.md").is_file()]
    files = [name for name in git("ls-files", "-z", "--cached", "--others", "--exclude-standard").split("\0") if name]
    documents = [name for name in files if name.endswith(".md") and not name.startswith(IMPORTED) and (ROOT / name).is_file()]
    for name in documents:
        path = ROOT / name
        text = path.read_text(encoding="utf-8")
        for target in LINK.findall(prose(text)):
            if re.match(r"[a-z][a-z0-9+.-]*:", target):
                continue
            place, _, heading = urllib.parse.unquote(target).partition("#")
            found = (path.parent / place).resolve() if place else path
            if not found.is_relative_to(ROOT) or not found.exists():
                problems.append(f"{name}: {target} leads nowhere")
            elif heading and heading not in anchors(found.read_text(encoding="utf-8")):
                problems.append(f"{name}: {target} has no such heading")
        try:
            now = controls(text)
        except ValueError as error:
            problems.append(f"{name}: {error}")
            continue
        if base:
            try:
                before = git("show", f"{base}:{name}")
                old = controls(before)
            except (subprocess.CalledProcessError, ValueError):
                continue  # it is new, or had none
            if before != text and not (now[0] > old[0] and now[1] > old[1]):
                problems.append(f"{name}: changed without a new revision and time")
    return documents, problems


if __name__ == "__main__":
    documents, problems = check(*sys.argv[1:2])
    for problem in problems:
        print(problem)
    print(f"{len(documents)} documents, {len(problems)} problems")
    sys.exit(bool(problems))
