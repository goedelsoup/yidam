"""Telling what a node *says* from what it *shows* — the Rust SDK's ``markdown`` module.

Private: it is graded through :func:`yidam_core.markers.update_node_regen`, which reads a node
through it (#2378). Masking rather than stripping, so every index survives; here an index is a
code point, so one character blanks to one space.
"""

from __future__ import annotations

import math
import re

from ._text import WHITE_SPACE as _WS


def split_inclusive(text: str) -> list[str]:
    """Rust's ``split_inclusive('\\n')``: each line with its ``\\n``, and no empty last piece."""
    out: list[str] = []
    start = 0
    while start < len(text):
        nl = text.find("\n", start)
        if nl == -1:
            out.append(text[start:])
            break
        out.append(text[start : nl + 1])
        start = nl + 1
    return out


def mask_code_spans(line: str) -> str:
    """Blank the contents of `` `…` `` pairs on one line. An unmatched backtick masks nothing."""
    ticks = [i for i, c in enumerate(line) if c == "`"]
    out: list[str] = []
    cursor = 0
    for k in range(0, len(ticks) - 1, 2):
        open_, close = ticks[k], ticks[k + 1]
        out.append(line[cursor : open_ + 1])
        out.append(" " * (close - open_ - 1))
        out.append("`")
        cursor = close + 1
    out.append(line[cursor:])
    return "".join(out)


# A list marker, and what must follow it.
_MARKER = re.compile(r"(?:[-+*]|[0-9]{1,9}[.)])(?= |$)")


def _fence_run(text: str) -> tuple[str, int, str]:
    """The run of backticks or tildes `text` starts with: its character, length and the rest."""
    text = text.strip(_WS)
    mark = text[:1]
    if mark not in ("`", "~"):
        return "", 0, text
    rest = text.lstrip(mark)
    return mark, len(text) - len(rest), rest


def _opens(text: str) -> bool:
    mark, run, rest = _fence_run(text)
    return run >= 3 and not (mark == "`" and "`" in rest)


class _Fences:
    """Which lines belong to a fenced block: the Rust SDK's ``Fences``, which says what it
    leaves out (#3085, #3137). Give it every line in order.
    """

    def __init__(self) -> None:
        # The column each open list item's text starts at, outermost first.
        self.items: list[int] = []
        # The fence that opened the block this is inside: its character, its length, and the
        # deepest column a fence closes it at.
        self.open: tuple[str, int, float] | None = None
        # Where the indented code that a marker's line started is indented to.
        self.code: int | None = None

    def shows(self, line: str) -> bool:
        line = line.expandtabs(4)
        text = line.lstrip(" ")
        if not text.strip(_WS):
            return self.open is not None
        column = len(line) - len(text)
        while self.items and column < self.items[-1]:
            self.items.pop()
            self.open = None
        if self.open is not None:
            mark, run, rest = _fence_run(text)
            if mark == self.open[0] and run >= self.open[1] and not rest and column <= self.open[2]:
                self.open = None
            return True
        if self.code is not None and column >= self.code:
            return False
        self.code = None
        deepest: float = math.inf
        while (marker := _MARKER.match(text.rstrip(_WS))) is not None:
            width = marker.end()
            rest = text[width:].lstrip(" ")
            gap = len(text) - width - len(rest)
            if gap > 4 or not rest.strip(_WS):
                item = column + width + 1
                self.items.append(item)
                self.code = item + 4 if _opens(rest) else None
                return False
            column += width + gap
            self.items.append(column)
            deepest = column + 3
            text = rest
        if _opens(text):
            mark, run, _ = _fence_run(text)
            self.open = (mark, run, deepest)
        return self.open is not None


def mask_code(text: str) -> str:
    """Blank fenced blocks whole, delimiters included, and inline code spans' contents."""
    out: list[str] = []
    fences = _Fences()
    for raw in split_inclusive(text):
        if raw.endswith("\n"):
            line, nl = raw[:-1], "\n"
        else:
            line, nl = raw, ""
        out.append(" " * len(line) if fences.shows(line) else mask_code_spans(line))
        out.append(nl)
    return "".join(out)
