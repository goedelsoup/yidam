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


def mask_code(text: str) -> str:
    """Blank fenced blocks whole, delimiters included, and inline code spans' contents."""
    out: list[str] = []
    fence: str | None = None
    for raw in split_inclusive(text):
        if raw.endswith("\n"):
            line, nl = raw[:-1], "\n"
        else:
            line, nl = raw, ""
        trimmed = line.lstrip(_WS)
        is_fence = trimmed.startswith("```") or trimmed.startswith("~~~")
        if fence is not None:
            # A ``` inside a ~~~ block does not end it.
            if trimmed.startswith(fence):
                fence = None
            out.append(" " * len(line))
        elif is_fence:
            fence = trimmed[:3]
            out.append(" " * len(line))
        else:
            out.append(mask_code_spans(line))
        out.append(nl)
    return "".join(out)
