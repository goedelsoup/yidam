"""Inputs shared by the executable graph model and the CLI suite."""

A, B, C, D = ("unit/" + name + ".yml" for name in "abcd")
X = "topic/x.yml"
REQUIRES = ("unit", "out", "requires", True)
GROUP = ("unit", "out", "requires", "sequence")
MIXED = [(A, "requires", "./b.yml"), (B, "amends", "a.yml")]

# Declarations are (owner class, direction, relationship, true or group).
# Each source is a node. Targets do not implicitly create nodes.
CASES = [
    ("reentry", [REQUIRES], [(A, "requires", "../../corpus/unit/a.yml")]),
    ("self-loop", [REQUIRES], [(A, "requires", "./a.yml")]),
    ("one-group", [GROUP, ("unit", "out", "amends", "sequence")], MIXED),
    ("separate-groups", [GROUP, ("unit", "out", "amends", "other")], MIXED),
    ("unrestricted", [], MIXED),
    (
        "incoming",
        [("topic", "in", "requires", "chain"), ("topic", "out", "returns", "chain")],
        [(A, "requires", r"..\topic\x.yml"), (X, "returns", "../unit//./a.yml")],
    ),
    (
        "wrong-end",
        [("topic", "out", "requires", True)],
        [(A, "requires", "../topic/x.yml"), (X, "requires", "../unit/a.yml")],
    ),
    (
        "transitive-groups",
        [
            GROUP,
            ("unit", "out", "bridge", "sequence"),
            ("topic", "in", "bridge", "revision"),
            ("unit", "out", "amends", "revision"),
        ],
        MIXED,
    ),
    (
        "overlapping-loops-and-a-separate-self-loop",
        [REQUIRES],
        [
            (A, "requires", "b.yml"),
            (B, "requires", "a.yml"),
            (B, "requires", "c.yml"),
            (C, "requires", "b.yml"),
            (C, "requires", "d.yml"),
            (D, "requires", "d.yml"),
        ],
    ),
    (
        "same-members-in-two-orders",
        [REQUIRES, ("unit", "out", "amends", "requires")],
        [(A, "requires", "a.yml"), (A, "amends", "a.yml")],
    ),
    (
        "missing-and-outside",
        [REQUIRES],
        [
            (A, "requires", "./missing.yml"),
            (A, "requires", "../../outside.yml"),
        ],
    ),
    (
        "external",
        [REQUIRES],
        [
            (A, "requires", "http://example.org/a.yml"),
            (A, "requires", "https://example.org/a.yml"),
        ],
    ),
]


def paths(runtime):
    def string(s):
        return runtime.Seq(map(runtime.CodePoint, s))

    root = runtime.Seq(map(string, ["repo", ".yidam", "corpus"]))

    def path(name):
        return root + runtime.Seq(map(string, name.split("/")))

    def relative(p):
        return "/".join(s.VerbatimString(False) for s in list(p)[len(root) :])

    return string, root, path, relative


def migration_cases(module, migration, runtime):
    written = [
        (A, "./b.yml"),
        (A, "./a.yml"),
        (B, "a.yml"),
        (X, "../unit/./b.yml"),
    ]
    for dest in [B, C, "topic/new.yml"]:
        yield migration_case(module, migration, runtime, written, A, dest)

    # A path can climb above the corpus and still resolve to an instance.
    # Move B with an inbound link, a self-link and an unchanged outbound link.
    reentry = [
        (A, "../../corpus/unit/b.yml"),
        (B, "../../corpus/unit/b.yml"),
        (B, "../../corpus/unit/a.yml"),
        (X, "../unit/a.yml"),
    ]
    yield migration_case(module, migration, runtime, reentry, B, "topic/new.yml")


def migration_case(module, migration, runtime, written, source, dest):
    string, root, path, relative = paths(runtime)
    model = migration.default__
    nodes = runtime.Set(path(src) for src, _ in written)
    links = [
        module.Link_Link(path(src), string(target), string("requires"))
        for src, target in written
    ]

    def describe(ids, link):
        r = module.default__.Resolve(root, ids, link.source, link.target)
        if not r.is_Local:
            raise ValueError(link)
        return {
            "source": relative(link.source),
            "relationship": link.rel.VerbatimString(False),
            "target": link.target.VerbatimString(False),
            "resolution": "Local",
            "path": relative(r.path),
        }

    args = root, nodes, path(source), path(dest)
    allowed = model.Allowed(*args)
    after = model.After(*args[1:]) if allowed else nodes
    return {
        "from": source,
        "to": dest,
        "allowed": allowed,
        "before": [describe(nodes, link) for link in links],
        "after": [
            describe(after, model.Rewrite(*args, link) if allowed else link)
            for link in links
        ],
    }


def link_cases(module, runtime):
    model = module.default__
    string, root, path, relative = paths(runtime)

    def resolution_kind(r):
        if r.is_Local:
            return "Local"
        if r.is_Missing:
            return "Missing"
        if r.is_Escape:
            return "Escape"
        if r.is_External:
            return "External"
        raise ValueError(r)

    for name, declarations, written in CASES:
        nodes = runtime.Map(
            {path(src): string(src.split("/")[0]) for src, _, _ in written}
        )
        ds = runtime.Set(
            module.Declaration_Declaration(
                string(owner),
                direction == "in",
                string(rel),
                string("" if group is True else group),
            )
            for owner, direction, rel, group in declarations
        )
        links = runtime.Set(
            module.Link_Link(path(src), string(target), string(rel))
            for src, rel, target in written
        )
        resolutions = []
        for src, rel, target in written:
            r = model.Resolve(root, runtime.Set(nodes), path(src), string(target))
            resolutions.append(
                {
                    "source": src,
                    "relationship": rel,
                    "target": target,
                    "resolution": resolution_kind(r),
                    "path": relative(r.path) if r.is_Local or r.is_Missing else None,
                }
            )
        # Every node in these inputs writes at least one link. Exercise
        # the path-aware S2/S3 predicate as well as the individual results.
        if model.ValidCorpus(root, runtime.Set(nodes), links) != all(
            item["resolution"] in ("Local", "External") for item in resolutions
        ):
            raise ValueError(f"ValidCorpus disagrees with resolution in {name}")
        reports = []
        for order, component in model.Reports(root, nodes, links, ds):
            projected = model.Project(root, nodes, links, ds, order)
            # Lint names only the relationships on internal edges, even
            # when other relationships connect two named groups.
            participating = []
            for rel in order:
                edges = model.Project(root, nodes, links, ds, runtime.Set([rel]))
                if any(a in component and b in component for a, b in edges):
                    participating.append(rel.VerbatimString(False))
            reports.append(
                {
                    "relationships": sorted(participating),
                    "order": sorted(s.VerbatimString(False) for s in order),
                    "members": sorted(map(relative, component)),
                    "edges": sorted(
                        [relative(a), relative(b)]
                        for a, b in projected
                        if a in component and b in component
                    ),
                }
            )
        yield {
            "name": name,
            "declarations": declarations,
            "links": resolutions,
            "reports": sorted(reports, key=lambda r: (r["members"], r["order"])),
        }
