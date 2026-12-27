#!/usr/bin/env python3
"""Replay docs/new-evidence.md in a new temporary Git repository. No model needed."""

import json
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import tempfile


def run(*args):
    return subprocess.check_output(args, text=True).strip()


def git(*args):
    return run("git", *args)


def report(*args):
    return json.loads(run("yidam", *args, "--format", "json"))


def commit(subject, *paths):
    git("add", "--", *paths)
    git("commit", "-qm", subject)


def checkpoint(tag, expected):
    git("tag", tag)
    clocks = {item["id"]: item for item in report("due")["clocks"]}
    pair = tuple(clocks[name]["state"] for name in ("catalog", "superseded"))
    print(f"{tag:16} catalog {pair[0]:4}  superseded {pair[1]:4}")
    for name in ("catalog", "superseded"):
        for subject in clocks[name].get("subjects", []):
            print("   ", subject)
    if pair != expected:
        raise SystemExit(f"Expected {expected}. Inspect yidam due at {tag}.")


def check_citations(audit, *nodes):
    entry = next(source for source in report(*audit)["sources"]
                 if source["entry"] == "station-register.md")
    print("Direct citations:", ", ".join(entry["cited_by"]))
    if set(entry["cited_by"]) != {str(node) for node in nodes}:
        raise SystemExit("Unexpected direct citations. Inspect yidam catalog audit.")


def revise_questions():
    # The first stale premise triggers question-unsupported. The second needs a reader.
    path = Path(".yidam/bench/questions.yml")
    text = path.read_text()
    start = text.index("  - id: pooling-the-canyon-outlet-record")
    end = text.index("  #", start)
    text = text[:start] + """  - id: pooling-the-canyon-outlet-record
    question: Can Canyon Outlet alone show how 7Q10 changed across the regulation boundary?
    kind: standing
    standing: inference
    cites:
      - gage/canyon-outlet
      - concept/low-flow
    why: >
      The register corrects the station coverage. The limit on comparison follows
      from that correction and is an inference.

""" + text[end:]
    start = text.index("  - id: year-regulation-changed")
    end = text.index("  - id:", start + 1)
    text = text[:start] + """  - id: year-regulation-changed
    question: In what year did regulation change upstream of Canyon Outlet?
    kind: unanswerable
    why: The corrected register orders events but gives no date.

""" + text[end:]
    path.write_text(text)
    commit("revise: remove the two-period premise from both evaluation questions", path)


def main():
    template = Path(__file__).resolve().parents[1] / "examples/streamflow/.yidam"
    # Keep the exercise isolated even when invoked from a Git hook or worktree.
    for key in list(os.environ):
        if key.startswith("GIT_"):
            del os.environ[key]
    for tool in ("git", "yidam"):
        if not shutil.which(tool):
            raise SystemExit(f"Install {tool} and put it on PATH before starting the lab.")
    os.environ.pop("YIDAM_ROOT", None)
    version = run("yidam", "--version")
    print(version)
    audit = ("catalog-audit",) if "catalog-audit " in run("yidam", "--help-all") else ("catalog", "audit")
    lab = tempfile.mkdtemp(prefix="yidam-evidence-")
    print("Lab directory:", lab)
    os.chdir(lab)
    git("init", "-q", "-b", "main")
    git("config", "user.name", "Streamflow lab")
    git("config", "user.email", "lab@example.invalid")
    git("config", "commit.gpgSign", "false")
    git("config", "tag.gpgSign", "false")
    shutil.copytree(template, ".yidam")
    Path(".yidam/config.toml").write_text("[due]\nsuperseded_after = 0\n")
    register = Path("register.txt")
    entry = Path(".yidam/catalog/station-register.md")
    gage = Path(".yidam/corpus/gage/canyon-outlet.yml")
    low = Path(".yidam/corpus/concept/low-flow.yml")
    citation = "  - target: ../../catalog/station-register.md\n    relationship: sourced-from\n"
    prior = "Keep both periods at Canyon Outlet separate for 7Q10 because operations changed."
    revised = "Canyon Outlet alone cannot support a before-and-after 7Q10 comparison."

    def pin():
        entry.write_text(f"""---
name: station-register
description: Fictional station coverage register.
type: dataset
obtained: true
location:
  - kind: file
    value: register.txt
    commit: {git("rev-parse", "HEAD")}
---

# Station register

The register describes coverage only.
""")

    register.write_text("Canyon Outlet covers both sides of the regulation change.\n")
    commit("genesis: preserve the first fictional station register", register)
    pin()
    gage.write_text(gage.read_text() + citation)
    description, properties = low.read_text().split("\nproperties:")
    low.write_text(f"{description}\n\n  {prior} [inference]\nproperties:{properties}")
    commit("establish: treat Canyon Outlet as a two-period record", ".yidam")
    checkpoint("settled", ("ok", "ok"))

    git("switch", "-qc", "phase/coverage")
    register.write_text("Correction: Canyon Outlet began after the regulation change. "
                        "Earlier rows belong to another station.\n")
    commit("refresh: record the corrected station register", register)
    checkpoint("source-changed", ("due", "ok"))
    pin()
    commit("refresh: pin the corrected edition of the station register", entry)
    checkpoint("repinned", ("ok", "due"))
    check_citations(audit, gage)

    if "--rel" in run("yidam", "neighbors", "--help"):
        print(run("yidam", "neighbors", "gage/canyon-outlet", "--in", "--depth", "2",
                  "--rel", "measured-by", "--rel", "downstream-of"))
        print(run("yidam", "neighbors", "gage/canyon-outlet", "--out", "--depth", "1",
                  "--rel", "sources-from"))
    else:
        print("This CLI shows the full neighborhood. Use the guide to trace each direction.")
        print(run("yidam", "neighbors", "gage/canyon-outlet", "--depth", "2"))

    # These are the reviewer's decisions for this fictional source.
    paragraphs = gage.read_text().split("\n\n")
    old = next(p for p in paragraphs if "spans both sides" in p)
    paragraphs[paragraphs.index(old)] = (
        "  The corrected station register places the first Canyon Outlet reading after\n"
        "  the regulation change. Earlier rows belong to another station. [verified]"
    )
    gage.write_text("\n\n".join(paragraphs))
    commit("revise: correct Canyon Outlet coverage from the station register", gage)
    checkpoint("gage-revised", ("ok", "ok"))

    low.write_text(low.read_text().replace(prior, revised) + citation)
    commit("withdraw: replace the two-period comparison with a coverage limit", low)
    git("tag", "claim-revised")
    print("Before revising the evaluation questions:")
    print(run("yidam", "lint"))
    revise_questions()
    print(run("yidam", "graph-check"))
    print(run("yidam", "lint"))
    git("switch", "-q", "main")
    git("merge", "--no-ff", "-m", "phase: coverage — correct the attribution of earlier rows",
        "phase/coverage")
    git("branch", "-d", "phase/coverage")
    checkpoint("reviewed", ("ok", "ok"))
    check_citations(audit, gage, low)

    for ref in ("settled", "gage-revised", "reviewed"):
        result = report("query", "gage -sources-from-> concept", "--select", "description",
                        "--at", ref)
        descriptions = [row["description"] for row in result["results"]]
        expected, absent = (revised, prior) if ref == "reviewed" else (prior, revised)
        if not any(expected in d for d in descriptions) or any(absent in d for d in descriptions):
            raise SystemExit(f"Unexpected Low flow text at {ref}")
        print(f"{ref:16} {expected}")
    print("Explore the saved history:\ncd", shlex.quote(lab))


if __name__ == "__main__":
    main()
