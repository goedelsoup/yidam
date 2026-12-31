"""Compare the SDK to the checked-in output of spec/fixtures.py."""

import json
from dataclasses import asdict
from pathlib import Path

import pytest

from yidam_core import git, markers

CASES = json.loads(
    (Path(__file__).parents[3] / "parity/dafny.json").read_text(encoding="utf-8")
)


@pytest.mark.parametrize("case", CASES["commits"], ids=lambda c: c["verb"])
def test_dafny_commits(case):
    verb = case["verb"]
    event = git.classify_commit("abc", f"{verb}: example")
    assert event.verb == verb
    assert event.kind.value == case["kind"]
    assert git.is_recognized_verb(verb) is case["recognized"]


@pytest.mark.parametrize("case", CASES["scans"], ids=lambda c: c["source"])
def test_dafny_scans(case):
    source = case["source"]
    scan = markers.scan_markers(source)
    assert markers.parse_markers(source) == scan.markers
    assert [dict(kind=m.kind_str(), **asdict(m)) for m in scan.markers] == case[
        "markers"
    ]
    assert [
        {"command": f.command, "line": f.line, "fault": f.fault.value}
        for f in scan.malformed
    ] == case["malformed"]
    assert [asdict(b) for b in scan.regen] == case["regen"]


@pytest.mark.parametrize("case", CASES["updates"], ids=lambda c: c["source"])
def test_dafny_updates(case):
    assert (
        markers.update_regen(case["source"], case["command"], case["replacement"])
        == case["result"]
    )
