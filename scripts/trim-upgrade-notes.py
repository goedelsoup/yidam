#!/usr/bin/env python3
"""Move old release sections of `docs/upgrading.md` to the page for their range.

    scripts/trim-upgrade-notes.py [--filed TAG] [--check]

`scripts/file-upgrade-notes.sh` runs this after it files a release, so the page is trimmed each
time it grows and nobody has to remember to do it (#2784).

The rule: `docs/upgrading.md` keeps the newest KEEP minor series that have a section on it, and
the section `--filed` names, which `release.yml` is about to read from there. Every other
`## cli/v…` section moves to the page for its range of SPAN minors. A page's name comes from the
version alone, so a page never has to be renamed as it fills and a link to it stays good.

The pages sit beside `upgrading.md` and not in a directory under it, because a note's relative
links are written to be read from `docs/`. A section therefore moves without one byte changed.

A page made here is also registered: its sidebar entry in `astro.config.mjs` and its row in
`prose-baseline.json`. `check-prose.mjs` puts every such page in Tier 1 by its name.

`--check` reports what would refuse the move and writes nothing. What is written is staged.

Exit: 0 done, 1 refused with nothing written.
Standard library only, and Python 3.9: it runs under the interpreter macOS ships.
"""

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

KEEP = 3
SPAN = 5

DOCS = Path("docs")
MAIN = DOCS / "upgrading.md"
ANCHOR = "<!-- file-upgrade-notes: new release sections go below this line -->"
INDEX_START = "<!-- trim-upgrade-notes: index -->"
INDEX_END = "<!-- /trim-upgrade-notes: index -->"
SIDEBAR = Path("yidam/web/docs/astro.config.mjs")
SIDEBAR_LINE = re.compile(r"^( *items: \[)(.*)(\], // trim-upgrade-notes)$", re.M)
BASELINE = Path("yidam/web/docs/scripts/prose-baseline.json")

TAG = re.compile(r"cli/v(\d+)\.(\d+)\.(\d+)(-.+)?")
PAGE = re.compile(r"upgrading-(\d+)-(\d+)-to-(\d+)-(\d+)\.md")


class Refused(Exception):
    pass


def version(tag):
    """A sort key for a release tag, or None. A candidate sorts before its release."""
    m = TAG.fullmatch(tag)
    return m and (int(m[1]), int(m[2]), int(m[3]), m[4] is None, m[4] or "")


def sections(text):
    """`text` as (what precedes the first `## `, [(heading, section text)]).

    Joined again, the parts are `text`. A `## ` inside a fence is an example and not a heading.
    """
    head, found, fence = [], [], None
    for line in text.splitlines(keepends=True):
        mark = re.match(r" {0,3}(`{3,}|~{3,})", line)
        if fence:
            if mark and mark[1].startswith(fence) and not line.strip().strip(fence[0]):
                fence = None
        elif mark:
            fence = mark[1]
        elif line.startswith("## "):
            found.append((line[3:].strip(), []))
        (found[-1][1] if found else head).append(line)
    return "".join(head), [(name, "".join(body)) for name, body in found]


def joined(head, parts):
    """The page again, one blank line between parts."""
    return "\n".join(p.strip("\n") + "\n" for p in [head, *(text for _, text in parts)])


def page_for(tag):
    major, minor = version(tag)[:2]
    first = minor // SPAN * SPAN
    return f"upgrading-{major}-{first}-to-{major}-{first + SPAN - 1}.md"


def label(page):
    m = PAGE.fullmatch(page)
    return f"{m[1]}.{m[2]} to {m[3]}.{m[4]}"


def new_page(page):
    m = PAGE.fullmatch(page)
    return (
        f"# Upgrade notes, {label(page)}\n\n"
        f"*The notes of the releases from `cli/v{m[1]}.{m[2]}` to `cli/v{m[3]}.{m[4]}`.*\n\n"
        "[Upgrade notes](upgrading.md) holds the newest releases and lists every older page.\n\n"
        "**A note's commands date from its release.** Read\n"
        "[what to set first](upgrading.md) before you run one from this page.\n"
    )


def slug(heading):
    """The anchor a release heading gets, on GitHub and on the site."""
    return re.sub(r"[^\w -]", "", heading.lower()).replace(" ", "-")


def index(pages):
    """The table of older pages. Each release carries the anchor its section had on this page."""
    rows = [
        f"This page holds the newest {KEEP} minor releases that have notes. Older ones are here:",
        "",
        "| Page | Releases |",
        "|---|---|",
    ]
    for page, (_, parts) in pages:
        links = ", ".join(
            f'<a id="{slug(tag)}"></a>[{tag[len("cli/v"):]}]({page}#{slug(tag)})' for tag, _ in parts
        )
        rows.append(f"| [{label(page)}]({page}) | {links} |")
    return "\n".join([INDEX_START, "", *rows, "", INDEX_END])


def plan(filed):
    """Every file the move would write, as {path: text}."""
    problems = []
    texts = {}
    for path in (MAIN, SIDEBAR, BASELINE):
        if path.is_file():
            texts[path] = path.read_text(encoding="utf-8")
        else:
            problems.append(f"{path} is missing")
    if problems:
        raise Refused(problems)

    page = texts[MAIN]
    for marker in (ANCHOR, INDEX_START, INDEX_END):
        if page.splitlines().count(marker) != 1:
            problems.append(f"{MAIN} must have exactly one line reading: {marker}")
    if len(SIDEBAR_LINE.findall(texts[SIDEBAR])) != 1:
        problems.append(f"{SIDEBAR} must have exactly one `items: […], // trim-upgrade-notes` line")
    if problems:
        raise Refused(problems)

    above, below = page.split(ANCHOR + "\n")
    lead, parts = sections(below)
    older = {
        p.name: sections(p.read_text(encoding="utf-8"))
        for p in DOCS.glob("upgrading-*.md") if PAGE.fullmatch(p.name)
    }

    seen = {}
    for name, held in [(MAIN.name, parts), *((n, p) for n, (_, p) in older.items())]:
        for tag, _ in held:
            if tag in seen:
                problems.append(f"'## {tag}' is on both docs/{seen[tag]} and docs/{name}")
            seen[tag] = name
            if name != MAIN.name and (not version(tag) or page_for(tag) != name):
                problems.append(f"docs/{name}: '## {tag}' does not belong on this page")
    if filed and seen.get(filed, MAIN.name) != MAIN.name:
        problems.append(f"{filed} already has its notes on docs/{seen[filed]}")
    if problems:
        raise Refused(problems)

    series = sorted({version(tag)[:2] for tag, _ in parts if version(tag)}, reverse=True)[:KEEP]
    stay = []
    for tag, text in parts:
        # A section for another layer has no page to go to, so it is left where it is.
        if tag == filed or not version(tag) or version(tag)[:2] in series:
            stay.append((tag, text))
        else:
            head, held = older.setdefault(page_for(tag), (new_page(page_for(tag)), []))
            held.append((tag, text))
    for _, held in older.values():
        held.sort(key=lambda part: version(part[0]), reverse=True)

    pages = sorted(older.items(), key=lambda p: version(p[1][1][0][0]), reverse=True)
    before, rest = above.split(INDEX_START)
    after = rest.split(INDEX_END)[1]
    out = {MAIN: joined(before + index(pages) + after + ANCHOR + "\n" + lead, stay)}
    out.update({DOCS / name: joined(head, held) for name, (head, held) in pages})

    entries = ", ".join(f"{{ slug: '{n[:-3]}', label: '{label(n)}' }}" for n, _ in pages)
    out[SIDEBAR] = SIDEBAR_LINE.sub(lambda m: f"{m[1]}{entries}{m[3]}", texts[SIDEBAR])
    # A page starts at no sentence over its ceiling, which is what a staged note is held to.
    rows = {**{name: 0 for name, _ in pages}, **json.loads(texts[BASELINE])}
    out[BASELINE] = json.dumps(dict(sorted(rows.items())), indent=2, ensure_ascii=False) + "\n"

    return {p: t for p, t in out.items() if not p.is_file() or p.read_text(encoding="utf-8") != t}


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--filed", metavar="TAG", help="the release being cut, which stays")
    parser.add_argument("--check", action="store_true", help="report a refusal and write nothing")
    args = parser.parse_args()
    try:
        writes = plan(args.filed)
    except Refused as refused:
        for problem in refused.args[0]:
            print(f"refused: {problem}", file=sys.stderr)
        return 1
    if args.check or not writes:
        return 0
    for path, text in writes.items():
        path.write_text(text, encoding="utf-8")
    subprocess.run(["git", "add", "--", *map(str, writes)], check=True)
    print(f"trimmed {MAIN}: wrote {', '.join(sorted(map(str, writes)))}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
