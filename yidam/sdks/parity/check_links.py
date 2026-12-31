"""Compare the executable Dafny examples with a supplied yidam binary.

Standard library only, and Python 3.9: it runs under the interpreter macOS ships.
"""

import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

PREFIX = ".yidam/corpus/"


def write_corpus(root, case):
    # JSON is a YAML subset. Only the source names create instance files.
    corpus = root / PREFIX
    sources = sorted({link["source"] for link in case["links"]})
    owners = {d[0] for d in case["declarations"]}
    for src in sources:
        if not re.fullmatch(r"[a-z]+/[a-z]+\.yml", src):
            raise ValueError(src)
        owner = src.split("/")[0]
        owners.add(owner)
        links = [
            {"relationship": link["relationship"], "target": link["target"]}
            for link in case["links"]
            if link["source"] == src
        ]
        file = corpus / src
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(json.dumps({"class": owner, "label": src, "links": links}))
    for owner in sorted(owners):
        if not re.fullmatch("[a-z]+", owner):
            raise ValueError(owner)
        edges = [
            {
                "relationship": rel,
                "direction": direction,
                "acyclic": group,
                "target": "unit",
            }
            for cls, direction, rel, group in case["declarations"]
            if cls == owner
        ]
        (corpus / f"{owner}.ont.yml").write_text(
            json.dumps(
                {
                    "name": owner,
                    "label": owner,
                    "description": "A class.",
                    "edges": edges,
                }
            )
        )


def query(binary, root, *args):
    return json.loads(
        subprocess.check_output([binary, *args, "--format", "json"], cwd=root)
    )


def check_resolution(case, graph):
    nodes = {node["node"]: node["links"] for node in graph["nodes"]}
    expected = case["links"]
    assert set(nodes) == {link["source"] for link in expected}, nodes
    for source, actual in nodes.items():
        written = [link for link in expected if link["source"] == source]
        assert len(written) == len(actual), (written, actual)
        for link, got in zip(written, actual):
            assert (
                link["target"] == got["target"]
                and link["relationship"] == got["relationship"]
            )
            # These fixtures contain no non-instance files at the targets.
            # HTTP(S) is a filesystem spelling to 'graph' (#3372).
            assert got["exists"] == (link["resolution"] == "Local"), (link, got)
            if link["resolution"] != "External":
                assert got["resolved"] == (link["path"] or ""), (link, got)


def check_cycles(case, lint):
    (check,) = [c for c in lint["checks"] if c["id"] == "edge-cycle"]
    pending = list(case["reports"])
    for violation in check["violations"]:
        detail = violation["detail"]
        anchor = violation["node"].removeprefix(PREFIX)
        # The report prints participating relationships before the group names.
        rels = re.findall(r"`([^`]+)`", detail.split(" declared ", 1)[0])
        assert rels, detail
        matches = [
            r
            for r in pending
            if r["members"][0] == anchor and sorted(rels) == r["relationships"]
        ]
        assert len(matches) == 1, (detail, pending)
        report = matches[0]
        pending.remove(report)
        if "links to itself" in detail:
            assert f"`{PREFIX}{anchor}` links to itself" in detail, detail
            members, loop = [anchor], [anchor, anchor]
        else:
            head, witness = detail.split("One loop: ")
            members, loop = [
                re.findall(r"`\.yidam/corpus/([^`]+)`", text)
                for text in (head, witness)
            ]
        assert members == report["members"], (detail, report)
        assert len(loop) > 1 and loop[0] == loop[-1] == anchor, detail
        for a, b in zip(loop, loop[1:]):
            assert [a, b] in report["edges"], (detail, report)
    assert not pending, pending


def check_migration(binary, root, case):
    before = {"links": case["before"], "declarations": []}
    write_corpus(root, before)
    # rename edits individual YAML lines. Give every target its own line.
    files = sorted((root / PREFIX).glob("*/*.yml"))
    for file in files:
        node = json.loads(file.read_text())
        text = f"class: {node['class']}\nlabel: {node['label']}\nlinks:\n"
        for link in node["links"]:
            text += f"  - relationship: {link['relationship']}\n"
            text += f"    target: {link['target']}\n"
        file.write_text(text)
    check_resolution(before, query(binary, root, "graph"))
    original = {file: file.read_bytes() for file in files}
    for key in ("from", "to"):
        if not re.fullmatch(r"[a-z]+/[a-z]+\.yml", case[key]):
            raise ValueError(case[key])
    run = subprocess.run(
        [binary, "rename", case["from"], case["to"], "--format", "json"],
        cwd=root,
        check=False,
        stdout=subprocess.PIPE,
    )
    report = json.loads(run.stdout)
    assert report["applied"] == case["allowed"], report
    if case["allowed"]:
        run.check_returncode()
    else:
        assert run.returncode != 0 and not report["moves"], report
        assert any("already exists" in reason for reason in report["blocked"]), report
        assert original == {file: file.read_bytes() for file in files}
    check_resolution({"links": case["after"]}, query(binary, root, "graph"))


def main(binary):
    if not __debug__:
        raise RuntimeError("CLI comparisons require Python assertions")
    fixtures = json.loads(
        Path(__file__).with_name("dafny.json").read_text(encoding="utf-8")
    )
    cases = fixtures["links"]
    assert cases and fixtures["migrations"]
    for case in fixtures["migrations"]:
        print("rename", case["from"], case["to"], flush=True)
        with tempfile.TemporaryDirectory() as directory:
            check_migration(binary, Path(directory), case)
    for case in cases:
        print(case["name"], flush=True)
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            write_corpus(root, case)
            check_resolution(case, query(binary, root, "graph"))
            check_cycles(case, query(binary, root, "lint", "--warn"))


if __name__ == "__main__":
    main(sys.argv[1])
