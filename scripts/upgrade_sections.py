#!/usr/bin/env python3
"""Find a release's section, or any heading, on a page of upgrade notes.

    scripts/upgrade_sections.py TAG              the section `release.yml` publishes for TAG
    scripts/upgrade_sections.py --headings FILE  `<line><TAB><heading>` per heading; `-` is stdin

Every reader of the upgrade notes finds its place by a heading, and a `## ` line inside a code
fence is an example and not a heading. The release step once read it as one, and published a note
without what followed (#3079). So the fences are read here and nowhere else: `release.yml` and
`file-upgrade-notes.sh` run this file, `trim-upgrade-notes.py` and `fleet-check.py` import it, and
the gates in `yidam/cli/tests/` run `--headings`.

A heading here starts its line. One that is indented has never opened a section.

A fence that is never closed is refused. Markdown runs it to the end of the page, so the note
would take every older release with it.

Exit: 0 done, 1 refused with nothing printed.
Standard library only, and Python 3.9: it runs under the interpreter macOS ships.
"""

import argparse
import io
import re
import sys

MAIN = "docs/upgrading.md"

BULLET = re.compile(r"([-+*]|\d{1,9}[.)])( +|$)")
# A backtick fence has no backtick after it on its line, or it would be a code span.
OPENS = re.compile(r"(`{3,})[^`]*$|(~{3,})")
HEADING = re.compile(r"#{1,6} ")


class Unclosed(Exception):
    """A fence the page opens and never closes. `line` is where, counted from 1."""

    def __init__(self, line):
        super().__init__(f"line {line} opens a code fence that is never closed")
        self.line = line


def indent(text):
    return len(text) - len(text.lstrip(" "))


def read(text):
    """Each line of `text`, with whether it is a heading.

    CommonMark's rules for a fence. It closes at a run of its own character at least as long as
    the one that opened it. Inside a list item it is indented from the item's text, and it ends
    with the item if nothing closes it first.
    """
    items = []  # The column each open list item's text starts at.
    fence, opened = None, 0
    # Not `splitlines`, which also splits at characters that end no line in Markdown.
    for number, line in enumerate(io.StringIO(text), 1):
        rest = line.rstrip("\r\n").expandtabs(4)
        blank = not rest.strip()
        while items and not blank and indent(rest) < items[-1]:
            items.pop()
            fence = None
        rest = rest[items[-1] if items else 0:]
        if fence:
            if indent(rest) <= 3 and re.fullmatch(rf"{fence[0]}{{{len(fence)},}}", rest.strip()):
                fence = None
            yield line, False
            continue
        while indent(rest) <= 3:
            bullet = BULLET.match(rest.lstrip(" "))
            if not bullet:
                break
            # Five spaces after a bullet are one, and then code that is indented by four.
            gap = len(bullet[2]) if 1 <= len(bullet[2]) <= 4 else 1
            width = indent(rest) + len(bullet[1]) + gap
            items.append((items[-1] if items else 0) + width)
            rest = rest[width:]
        opens = OPENS.match(rest.lstrip(" ")) if indent(rest) <= 3 else None
        if opens:
            fence, opened = opens[1] or opens[2], number
        yield line, bool(HEADING.match(line))
    if fence and not items:
        raise Unclosed(opened)


def headings(text):
    """[(line number, heading)], each heading with its `#`s."""
    return [(n, line.rstrip()) for n, (line, heading) in enumerate(read(text), 1) if heading]


def sections(text):
    """`text` as (what precedes the first `## `, [(heading, section text)]).

    Joined again, the parts are `text`.
    """
    head, found = [], []
    for line, heading in read(text):
        if heading and line.startswith("## "):
            found.append((line[3:].strip(), []))
        (found[-1][1] if found else head).append(line)
    return "".join(head), [(name, "".join(body)) for name, body in found]


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    asked = parser.add_mutually_exclusive_group(required=True)
    asked.add_argument("tag", nargs="?", metavar="TAG", help=f"print its section of {MAIN}")
    asked.add_argument("--headings", metavar="FILE", help="list the headings of FILE")
    args = parser.parse_args()

    path = args.headings or MAIN
    if path == "-":
        text = sys.stdin.buffer.read().decode("utf-8")
    else:
        with open(path, encoding="utf-8", newline="") as page:
            text = page.read()
    try:
        if args.headings:
            out = "".join(f"{number}\t{heading}\n" for number, heading in headings(text))
        else:
            # Without the heading, which is the release's own title. Nothing for a tag that has
            # no section: that release publishes the generated list alone.
            out = "".join(
                body.partition("\n")[2] for name, body in sections(text)[1] if name == args.tag
            )
    except Unclosed as unclosed:
        print(f"refused: {path}: {unclosed}", file=sys.stderr)
        return 1
    sys.stdout.buffer.write(out.encode("utf-8"))
    return 0


if __name__ == "__main__":
    sys.exit(main())
