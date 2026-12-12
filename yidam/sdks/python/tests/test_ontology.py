"""`source_classes` — the derivation `orphan-in` exempts on.

Held here rather than as a parity fixture: it is not on the parity function list, so
`parity-check` neither requires nor runs one. That is a gap worth closing — three
transcriptions of one subtle rule pinned only by themselves is the failure the parity loop
exists to prevent, one function over — but promoting it is a parity-surface change and
belongs in its own PR.
"""

from yidam_core.ontology import (
    OntologyClass,
    OntologyEdge,
    OntologyMetric,
    is_acyclic_group,
    parse_class,
    source_classes,
)


def cls(name: str, edges: list[tuple[str, str]]) -> OntologyClass:
    return OntologyClass(
        name=name,
        edges=[
            OntologyEdge(relationship="r", target=target, direction=direction)
            for target, direction in edges
        ],
    )


def test_a_class_another_class_points_at_is_not_a_source_class() -> None:
    """The correction: an inbound relationship declared from the authoring end."""
    classes = [cls("gage", [("concept", "out")]), cls("concept", [("concept", "out")])]
    sources = source_classes(classes)
    assert "concept" not in sources
    assert "gage" in sources


def test_a_self_edge_does_not_make_a_class_pointed_at() -> None:
    """A self-relation has endpoints, so it cannot mean every instance is cited."""
    assert source_classes([cls("reach", [("reach", "out")])]) == {"reach"}


def test_a_class_declaring_no_edges_is_not_a_source_class() -> None:
    """Silence is not a declaration."""
    assert source_classes([cls("quiet", [])]) == set()


def test_a_directionless_declaration_exempts_neither_end() -> None:
    """An ambiguous declaration exempts neither end."""
    assert source_classes([cls("a", [("b", "")]), cls("b", [("c", "out")])]) == set()


# `metrics:` (RFC-0071) and an edge's `cardinality:` (RFC-0072), read leniently and as
# written. The compiled schema is pinned by the parity fixtures; these pin the read itself.


def test_a_metric_is_read_as_written() -> None:
    """A metric is kept as written: no aggregate vocabulary, no check that `over` exists."""
    cls = parse_class(
        "transfer",
        "metrics:\n"
        "  - name: total_amount\n"
        "    aggregate: sum\n"
        "    over: amount\n"
        "    by: currency\n"
        "    description: One total per currency.\n"
        "  - name: tally\n"
        "    aggregate: median\n"
        "    over: nowhere\n",
    )
    assert cls.metrics == [
        OntologyMetric(
            name="total_amount",
            aggregate="sum",
            over="amount",
            by="currency",
            description="One total per currency.",
        ),
        OntologyMetric(name="tally", aggregate="median", over="nowhere"),
    ]


def test_a_malformed_metric_costs_only_itself() -> None:
    """A non-mapping or nameless entry is no metric; its neighbours and the rest are kept."""
    cls = parse_class(
        "transfer",
        "properties:\n"
        "  - name: amount\n"
        "    type: number\n"
        "edges:\n"
        "  - relationship: from\n"
        "    target: account\n"
        "metrics:\n"
        "  - contributions\n"
        "  - aggregate: count\n"
        "  - name: 7\n"
        '  - name: ""\n'
        "  - name: n\n"
        "    aggregate: [count]\n"
        "    over: {a: b}\n",
    )
    assert len(cls.properties) == 1
    assert len(cls.edges) == 1
    assert cls.metrics == [OntologyMetric(name="n")]
    for content in ("metrics: count\n", "metrics: {name: n}\n", "metrics: ~\n"):
        assert parse_class("transfer", content).metrics == []


def test_an_edge_cardinality_is_a_string_or_absent() -> None:
    """A cardinality is a string as written, or absent."""
    cls = parse_class(
        "parameter",
        "edges:\n"
        "  - relationship: parameter-of\n"
        "    target: model\n"
        "    cardinality: one\n"
        "  - relationship: cites\n"
        "    target: source\n"
        "    cardinality: [one, many]\n"
        "  - relationship: notes\n"
        "    target: memo\n",
    )
    assert [e.cardinality for e in cls.edges] == ["one", "", ""]


def test_an_edge_is_acyclic_only_when_it_says_true() -> None:
    """``acyclic`` is declared only by ``true`` here: ``false``, a quoted ``true`` and absence are not."""
    cls = parse_class(
        "unit",
        "edges:\n"
        "  - relationship: requires\n"
        "    target: unit\n"
        "    acyclic: true\n"
        "  - relationship: part-of\n"
        "    target: course\n"
        "    acyclic: false\n"
        "  - relationship: amends\n"
        "    target: unit\n"
        "    acyclic: 'true'\n"
        "  - relationship: notes\n"
        "    target: memo\n",
    )
    assert [e.acyclic for e in cls.edges] == [True, False, False, False]


def test_an_edge_names_an_acyclic_group_with_a_slug() -> None:
    """A slug names an acyclic group; an empty string, a quoted boolean and a phrase do not (#2382)."""
    cls = parse_class(
        "unit",
        "edges:\n"
        "  - relationship: requires\n"
        "    target: unit\n"
        "    acyclic: prerequisite\n"
        "  - relationship: builds-on\n"
        "    target: unit\n"
        "    acyclic: true\n"
        "  - relationship: amends\n"
        "    target: unit\n"
        "    acyclic: ''\n"
        "  - relationship: cites\n"
        "    target: unit\n"
        "    acyclic: 'false'\n"
        "  - relationship: notes\n"
        "    target: unit\n"
        "    acyclic: Prerequisite Order\n",
    )
    assert [(e.acyclic, e.acyclic_group) for e in cls.edges] == [
        (True, "prerequisite"),
        (True, ""),
        (False, ""),
        (False, ""),
        (False, ""),
    ]
    assert is_acyclic_group("prerequisite-order")
    for s in ["", "true", "false", "Order", "an order", "-order"]:
        assert not is_acyclic_group(s), s


def test_a_yaml_boolean_word_names_no_acyclic_group() -> None:
    """``acyclic: no`` must not declare a group where another reader sees ``false`` (#2382)."""
    for s in ["y", "n", "yes", "no", "on", "off"]:
        assert not is_acyclic_group(s), s
    cls = parse_class(
        "unit",
        "edges:\n"
        "  - relationship: requires\n"
        "    target: unit\n"
        "    acyclic: 'no'\n"
        "  - relationship: amends\n"
        "    target: unit\n"
        "    acyclic: 'off'\n"
        "  - relationship: cites\n"
        "    target: unit\n"
        "    acyclic: 'yes'\n",
    )
    assert [(e.acyclic, e.acyclic_group) for e in cls.edges] == [(False, "")] * 3
