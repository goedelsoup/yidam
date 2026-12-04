"""The other names a node or a class declares (RFC-0076).

``aliases:`` lists a node's other spellings, and a class may name properties whose values are
names too, in ``alias_properties:``. This module reads both into one list, each name exactly as
written. It does not judge: an entry that cannot be read is dropped, and whether two good
entries collide, and how two names are compared, is the caller's question.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any

from ._text import WHITE_SPACE
from .corpus import CorpusInstance

#: The kinds an entry may write, in the order the RFC lists them.
KINDS = ("former", "abbreviation")

@dataclass
class Alias:
    """One other name, as written, with where it came from."""

    #: The spelling, exactly as the entry wrote it.
    name: str
    #: The entry's ``kind:``, if it wrote one: ``"former"`` or ``"abbreviation"``.
    kind: str | None
    #: The ``alias_properties:`` property the name was read from, or ``None`` for ``aliases:``.
    property: str | None


def _named(name: str, kind: str | None, prop: str | None) -> Alias | None:
    """The alias, or ``None`` when ``name`` is empty or ``White_Space`` alone."""
    if all(ch in WHITE_SPACE for ch in name):
        return None
    return Alias(name, kind, prop)


def _entry(v: Any) -> Alias | None:
    if isinstance(v, str):
        return _named(v, None, None)
    if not isinstance(v, dict):
        return None
    if any(k not in ("name", "kind") for k in v):
        return None
    kind = v.get("kind")
    if kind is not None and (not isinstance(kind, str) or kind not in KINDS):
        return None
    name = v.get("name")
    return _named(name, kind, None) if isinstance(name, str) else None


def read_aliases(instance: CorpusInstance, alias_properties: list[str]) -> list[Alias]:
    """The aliases ``instance`` declares: its own ``aliases:``, then the values of the
    properties its class names in ``alias_properties``.

    An entry that cannot be read is left out. Two equal entries are both kept, and so is one
    equal to the label.
    """
    out: list[Alias] = []
    aliases = instance.extra.get("aliases")
    if isinstance(aliases, list):
        for v in aliases:
            a = _entry(v)
            if a is not None:
                out.append(a)
    properties = instance.properties or {}
    for prop in alias_properties:
        value = properties.get(prop)
        for v in value if isinstance(value, list) else [value]:
            if isinstance(v, str):
                a = _named(v, None, prop)
                if a is not None:
                    out.append(a)
    return out
