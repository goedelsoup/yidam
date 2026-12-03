"""The corpus node, as it is written on disk.

This module used to hold a Markdown parser — ``parse_node``, ``extract_claims``,
``extract_links`` — that three SDKs agreed about exactly and no product ever called. The
argument is in the Rust reference's ``corpus.rs``; the short version is that a node is a YAML
document, RFC-0002 said so, RFC-0013 closed the question, and neither function the close
specified was ever written.

Unknown top-level keys are KEPT, in ``extra``. Closing the shape rejected 117 nodes of 117 in
one derived repository, and dropping them silently is worse.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any

import yaml

_DECLARED = {
    "class", "label", "description", "properties", "links", "cites", "references", "refuses",
    "not_refusals", "withholds",
}

_TIMESTAMP = "tag:yaml.org,2002:timestamp"


class _InstanceLoader(yaml.SafeLoader):
    """``SafeLoader`` with the timestamp resolver removed.

    **This is the one place the three SDKs would silently disagree, and it is not a corner
    case: 41% of the nodes in the measured population carry a date.** PyYAML implements YAML
    1.1, where an unquoted ``1886-07-04`` resolves to ``datetime.date`` — which ``json.dumps``
    then refuses outright. ``serde_yaml`` and the ``yaml`` package both read it as the string
    ``"1886-07-04"``, and so does every consumer of these values, which read them as text.

    So the resolver goes, and the scalar falls through to ``str`` carrying its source
    spelling. ``parse_instance/unquoted-dates-stay-text.toml`` is the fixture that fails when
    this class is replaced by a plain ``SafeLoader``.

    Scoped to this module rather than applied to ``ontology.py``: that reads ``.ont.yml``,
    where a date *value* appears in none of the corpora measured, and changing a shipped
    parity function's behaviour is not something to do in passing.
    """


_InstanceLoader.yaml_implicit_resolvers = {
    ch: [(tag, regexp) for tag, regexp in resolvers if tag != _TIMESTAMP]
    for ch, resolvers in yaml.SafeLoader.yaml_implicit_resolvers.items()
}


@dataclass
class CorpusLink:
    """One relationship, as the instance wrote it."""

    target: str | None = None
    relationship: str | None = None
    #: A standing, or a list of them. Carried here; graded by ``edge-untagged`` (#587).
    claim_tag: Any = None
    source: str | None = None


@dataclass
class ExternalCitation:
    """One claim resting on a node in an installed dependency (RFC-0019)."""

    package: str | None = None
    node: str | None = None
    commit: str | None = None
    tag: str | None = None
    span: str | None = None


@dataclass
class Refusal:
    """One refusal a node declares in its own prose (RFC-0045).

    ``span`` quotes the sentence verbatim, for the reason a citation quotes one; ``inference``
    says in a few words what it declines to conclude, and no check reads it. A field rather than
    a fourth tag: a refusal is not a standing, and the sentence usually carries a tag of its own.
    """

    span: str | None = None
    inference: str | None = None


@dataclass
class NotRefusal:
    """A paragraph of the node's prose a person ruled is not a refusal (RFC-0057).

    The other direction of a ruling. ``span`` quotes the prose as a :class:`Refusal`'s does.
    Its own list rather than a flag on :class:`Refusal`, because a ``refuses:`` entry is one an
    artifact must answer and a ruled non-refusal is the opposite.
    """

    span: str | None = None


@dataclass
class Withheld:
    """A relationship the node's class authors that this node leaves unwritten on purpose (#2052).

    ``span`` quotes the sentence of the node's own prose that says why the edge is not there.
    ``only-instance-of`` honours an entry only while its span is in the prose, so an entry that
    argues nothing silences nothing.
    """

    relationship: str | None = None
    span: str | None = None


@dataclass
class CorpusInstance:
    """A corpus node: ``.yidam/corpus/<class>/<name>.yml``."""

    cls: str | None = None
    label: str | None = None
    description: str | None = None
    properties: dict[str, Any] | None = None
    links: list[CorpusLink] | None = None
    #: References to things that are not nodes: an issue, a crate, a catalog entry, a decision.
    #: Each entry is a reference in RFC-0032's grammar, as a string —
    #: :func:`yidam_core.uri.parse_reference` is the reader, and a dataclass here would be a
    #: second encoding of the identifier the grammar already spells. Named rather than left to
    #: ``extra``'s passthrough, because a destination that is not named is a convention (#783).
    references: list[str] | None = None
    #: The refusals this node's prose makes, each quoted verbatim (RFC-0045). Named for
    #: ``references``' reason: a field that is named is one a check can read.
    refuses: list[Refusal] | None = None
    #: The paragraphs a person ruled are not refusals, each quoted verbatim (RFC-0057).
    not_refusals: list[NotRefusal] | None = None
    #: The relationships its class authors that this node leaves unwritten, each with the
    #: span of its own prose that says why (#2052).
    withholds: list[Withheld] | None = None
    cites: list[ExternalCitation] | None = None
    #: Every other top-level key, kept rather than dropped.
    extra: dict[str, Any] = field(default_factory=dict)


def _str(v: Any) -> str | None:
    return v if isinstance(v, str) else None


def parse_instance(text: str) -> CorpusInstance:
    """Parse one corpus node.

    No ``path`` argument, and RFC-0013 specified one: its only use was deriving the node's
    kind from its directory, which is the Markdown model's move and the one RFC-0002 rejected
    when it made ``class:`` explicit. Unparseable is the empty instance rather than a raise —
    one bad file must not take a corpus down.
    """
    try:
        doc = yaml.load(text, Loader=_InstanceLoader)
    except yaml.YAMLError:
        return CorpusInstance()
    if not isinstance(doc, dict):
        return CorpusInstance()

    links = None
    if isinstance(doc.get("links"), list):
        links = []
        for item in doc["links"]:
            m = item if isinstance(item, dict) else {}
            links.append(
                CorpusLink(
                    target=_str(m.get("target")),
                    relationship=_str(m.get("relationship")),
                    claim_tag=m.get("claim_tag"),
                    source=_str(m.get("source")),
                )
            )

    cites = None
    if isinstance(doc.get("cites"), list):
        cites = []
        for item in doc["cites"]:
            m = item if isinstance(item, dict) else {}
            cites.append(
                ExternalCitation(
                    package=_str(m.get("package")),
                    node=_str(m.get("node")),
                    commit=_str(m.get("commit")),
                    tag=_str(m.get("tag")),
                    span=_str(m.get("span")),
                )
            )

    # Every entry kept as written, including a non-string: the reader is `parse_reference` and a
    # lint check is what reports an entry it cannot read. Dropping one here would hide it from
    # the check that exists to name it.
    references = None
    if isinstance(doc.get("references"), list):
        references = [r if isinstance(r, str) else str(r) for r in doc["references"]]

    refuses = None
    if isinstance(doc.get("refuses"), list):
        refuses = []
        for item in doc["refuses"]:
            m = item if isinstance(item, dict) else {}
            refuses.append(Refusal(span=_str(m.get("span")), inference=_str(m.get("inference"))))

    not_refusals = None
    if isinstance(doc.get("not_refusals"), list):
        not_refusals = []
        for item in doc["not_refusals"]:
            m = item if isinstance(item, dict) else {}
            not_refusals.append(NotRefusal(span=_str(m.get("span"))))

    withholds = None
    if isinstance(doc.get("withholds"), list):
        withholds = []
        for item in doc["withholds"]:
            m = item if isinstance(item, dict) else {}
            withholds.append(
                Withheld(relationship=_str(m.get("relationship")), span=_str(m.get("span")))
            )

    props = doc.get("properties")
    return CorpusInstance(
        cls=_str(doc.get("class")),
        label=_str(doc.get("label")),
        description=_str(doc.get("description")),
        properties=props if isinstance(props, dict) else None,
        links=links,
        references=references,
        refuses=refuses,
        not_refusals=not_refusals,
        withholds=withholds,
        cites=cites,
        extra={k: v for k, v in doc.items() if k not in _DECLARED},
    )


def instance_to_json(inst: CorpusInstance) -> dict[str, Any]:
    """This node as one JSON-shaped dict, the cross-language form of the contract.

    ``extra`` is nested here and flattened on disk, deliberately: flattening is how the keys
    are read, and nesting is how they are compared. A fixture that could not tell a declared
    key from a coined one would pass while the split it exists to check was broken.

    ``cls`` is spelled ``class`` here, because ``class`` is a Python keyword and the wire name
    is the contract's.
    """
    return {
        "class": inst.cls,
        "label": inst.label,
        "description": inst.description,
        "properties": inst.properties,
        "links": (
            None
            if inst.links is None
            else [
                {
                    "target": l.target,
                    "relationship": l.relationship,
                    "claim_tag": l.claim_tag,
                    "source": l.source,
                }
                for l in inst.links
            ]
        ),
        "references": inst.references,
        "refuses": (
            None
            if inst.refuses is None
            else [{"span": r.span, "inference": r.inference} for r in inst.refuses]
        ),
        "not_refusals": (
            None
            if inst.not_refusals is None
            else [{"span": r.span} for r in inst.not_refusals]
        ),
        "withholds": (
            None
            if inst.withholds is None
            else [{"relationship": w.relationship, "span": w.span} for w in inst.withholds]
        ),
        "cites": (
            None
            if inst.cites is None
            else [
                {
                    "package": c.package,
                    "node": c.node,
                    "commit": c.commit,
                    "tag": c.tag,
                    "span": c.span,
                }
                for c in inst.cites
            ]
        ),
        "extra": inst.extra,
    }
