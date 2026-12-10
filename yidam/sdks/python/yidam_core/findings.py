"""The finding records a node carries, kept out of what the node says.

``yidam propose`` and a reader's ``doubt`` (RFC-0088) write records under a top-level
``yidam:`` key — in a node, which is YAML, or in a catalog entry's frontmatter. A record's
``detail`` is the gate's sentence about the node, or a reader's question about it; it is not
something the node says. A scanner that reads the file's text cannot tell, so it reads through
:func:`mask_findings` first.

Until #2378 only the CLI had this. A REGEN block quoted in a ``detail`` was a block to
:func:`yidam_core.markers.scan_markers`, and ``update_regen`` wrote a value into the record's
words — after which the record no longer answered to its id, a hash of its check and detail.
"""

from __future__ import annotations

from ._markdown import split_inclusive as _split_inclusive
from ._text import WHITE_SPACE as _WS

#: The top-level key the records sit under.
CONTAINER = "yidam"


def _is_fence(line: str) -> bool:
    return line.rstrip(_WS) == "---"


def _yaml_region(text: str) -> tuple[int, int] | None:
    """Index range of a document's YAML: the frontmatter, or the whole text when it opens no
    header. ``None`` for a header that opens and never closes. The fence rule is the CLI
    parser's (``yidam_core::frontmatter`` in the Rust SDK)."""
    trimmed_at = len(text) - len(text.lstrip("\n"))
    rest = text[trimmed_at:]
    first = rest.find("\n")
    if first == -1 or not _is_fence(rest[:first]):
        return (0, len(text))
    yaml_offset = first + 1
    at = yaml_offset
    while at < len(rest):
        newline = rest.find("\n", at)
        line_end = len(rest) if newline == -1 else newline
        if _is_fence(rest[at:line_end]):
            return (trimmed_at + yaml_offset, trimmed_at + at)
        at = line_end + 1
    return None


def _opens_block(line: str) -> bool:
    """Whether ``line`` opens a top-level ``yidam:`` block: the key followed by nothing, a
    comment or a flow mapping. ``yidam: a tool for…`` is a sentence."""
    if not line.startswith(CONTAINER + ":"):
        return False
    rest = line[len(CONTAINER) + 1 :].strip(_WS)
    return rest == "" or rest.startswith("{") or rest.startswith("#")


def mask_findings(text: str) -> str:
    """``text`` with its top-level ``yidam:`` block blanked to spaces, every index kept.

    What a whole-text reader of a node reads instead of the node's text (#2378). Pass a node
    file's text through this before :func:`yidam_core.markers.scan_markers` or
    :func:`yidam_core.markers.parse_markers`; write with
    :func:`yidam_core.markers.update_node_regen`, which masks for you.

    Each character of the block becomes one space — one *index unit*, which is a code point
    here and a byte in the Rust SDK — and line endings are kept, a ``\\r`` included. The block
    is found as text, not parsed. A header that never closes is read as YAML whole. A comment
    at column zero does not end the block; any other non-blank line at column zero does.
    """
    key = CONTAINER + ":"
    if not any(
        (i == 0 or text[i - 1] == "\n")
        for i in _find_all(text, key)
    ):
        return text
    region = _yaml_region(text)
    start, end = region if region is not None else (0, len(text))
    out: list[str] = [text[:start]]
    inside = False
    for raw in _split_inclusive(text[start:end]):
        line = raw.rstrip("\r\n")
        nl = raw[len(line) :]
        top_level = line.strip(_WS) != "" and not line.startswith((" ", "\t", "#"))
        if inside and top_level:
            inside = False
        if not inside and _opens_block(line):
            inside = True
        if inside:
            out.append(" " * len(line))
            out.append(nl)
        else:
            out.append(raw)
    out.append(text[end:])
    return "".join(out)


def _find_all(text: str, needle: str):
    at = text.find(needle)
    while at != -1:
        yield at
        at = text.find(needle, at + 1)
