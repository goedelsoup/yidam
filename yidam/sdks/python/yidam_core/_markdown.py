"""Telling what a node *says* from what it *shows* — the Rust SDK's ``markdown`` module.

Private: it is graded through :func:`yidam_core.markers.update_node_regen`, which reads a node
through it (#2378). Masking rather than stripping, so every index survives; here an index is a
code point, so one character blanks to one space.
"""

from __future__ import annotations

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


def _fence_run(line: str) -> tuple[str, int, str]:
    """The run of backticks or tildes `line` starts with: its character, length and the rest."""
    line = line.strip(_WS)
    mark = line[:1]
    if mark not in ("`", "~"):
        return "", 0, line
    rest = line.lstrip(mark)
    return mark, len(line) - len(rest), rest


def mask_code(text: str) -> str:
    """Blank fenced blocks whole, delimiters included, and inline code spans' contents.

    A block closes at a fence of its own character, at least as long, with nothing after it: the
    Rust SDK's ``Fences``, which says what it leaves out (#3085).
    """
    out: list[str] = []
    # The character and length of the fence that opened the block this is inside.
    fence: tuple[str, int] | None = None
    for raw in split_inclusive(text):
        if raw.endswith("\n"):
            line, nl = raw[:-1], "\n"
        else:
            line, nl = raw, ""
        mark, run, rest = _fence_run(line)
        if fence is not None:
            if mark == fence[0] and run >= fence[1] and not rest:
                fence = None
            out.append(" " * len(line))
        elif run >= 3 and not (mark == "`" and "`" in rest):
            fence = (mark, run)
            out.append(" " * len(line))
        else:
            out.append(mask_code_spans(line))
        out.append(nl)
    return "".join(out)
