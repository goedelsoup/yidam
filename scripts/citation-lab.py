#!/usr/bin/env python3
"""Replay docs/across-repositories.md, optionally adding the claim trace lab."""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

NODE = "gage/canyon-outlet"
FILE = f".yidam/corpus/{NODE}.yml"
FIRST = "Canyon Outlet covers both sides of the regulation change."
CORRECTED = "Canyon Outlet began after the change. Earlier rows belong to another station."
ASK = ".yidam/asks/registry/coverage.md"


def run(repo, *args, expect=0):
    result = subprocess.run(args, cwd=repo, text=True, capture_output=True)
    if result.returncode != expect:
        raise SystemExit(f"{repo.name}: {args} exited {result.returncode}\n"
                         f"{result.stdout}\n{result.stderr}")
    return result.stdout.strip()


def git(repo, *args):
    return run(repo, "git", *args)


def write(repo, path, text):
    dest = repo / path
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.write_text(text, encoding="utf-8")


def commit(repo, subject, tag):
    git(repo, "add", ".yidam", ".gitignore")
    git(repo, "commit", "-qm", subject)
    git(repo, "tag", tag)
    return git(repo, "rev-parse", "HEAD")


def init(repo, record):
    repo.mkdir()
    git(repo, "init", "-q", "-b", "main")
    git(repo, "config", "user.name", "Citation lab")
    git(repo, "config", "user.email", "lab@example.invalid")
    git(repo, "config", "commit.gpgSign", "false")
    git(repo, "config", "tag.gpgSign", "false")
    write(repo, ".gitignore", ".yidam/tonpa/*/\n")
    write(repo, ".yidam/corpus/gage.ont.yml", """class: gage
label: Gage
description: A station recording discharge.
""")
    write(repo, ".yidam/catalog/log.md", f"""---
name: log
description: Fictional {repo.name} station log.
type: dataset
obtained: true
---

# Station log

{record}
""")


def station(description):
    return f"""class: gage
label: Canyon Outlet
description: |
  {description}
links:
  - target: ../gage.ont.yml
    relationship: instance-of
  - target: ../../catalog/log.md
    relationship: sourced-from
"""


def record_review(repo, first, current, span):
    resolved = first != current
    reason = ("The corrected registry agrees with our log. Exclude earlier rows from this station."
              if resolved else
              "We dispute the registry. Our installation log puts the earlier rows in doubt.")
    write(repo, FILE, station(f"Our log dates installation after the change. [verified]\n\n"
                              f"  {reason} [inference]") + f"""cites:
  - package: registry
    node: {NODE}
    commit: {current}
    tag: verified
    span: {span}
""")
    status = f"answered\nanswered_at: {current}" if resolved else "open"
    write(repo, ASK, f"""---
pin: {first}
node: {NODE}
status: {status}
---

# Does the registry assign the earlier rows to another station?
""")


def inspect(repo, stage, citation, expected, *, moved=False, drift=False):
    # Start a fresh server for each installed version. The MCP handler reads its snapshot.
    with (repo.parent / "server.log").open("a") as log, subprocess.Popen(
            ["yidam", "serve", "--mcp"], cwd=repo, text=True, stderr=log,
            stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
        def rpc(method, params, request_id=None):
            msg = dict(jsonrpc="2.0", method=method, params=params)
            if request_id is not None:
                msg["id"] = request_id
            server.stdin.write(json.dumps(msg) + "\n")
            server.stdin.flush()
            if request_id is not None:
                for line in server.stdout:
                    reply = json.loads(line)
                    if reply.get("id") == request_id:
                        return reply["result"]
                raise SystemExit("MCP server stopped before replying")

        def tool(number, name, **args):
            result = rpc("tools/call", dict(name=name, arguments=args), number)
            if result.get("isError"):
                raise SystemExit(result["content"][0]["text"])
            return result.get("structuredContent") or json.loads(result["content"][0]["text"])

        rpc("initialize", dict(protocolVersion="2025-06-18", capabilities={},
                               clientInfo=dict(name="citation-lab", version="1")), 1)
        rpc("notifications/initialized", {})
        hits = tool(2, "retrieve", query="Canyon Outlet", k=5)["results"]
        print(stage, [(hit["id"], hit["origin"]) for hit in hits])
        if {(hit["id"], hit["origin"]) for hit in hits} != {
            (NODE, None), ("registry::" + NODE, "registry")
        }:
            raise SystemExit("Expected the two station records with distinct origins")
        foreign = tool(3, "get_node", id="registry::" + NODE)
        if expected not in foreign["content"]:
            raise SystemExit("Unexpected installed station text")
        verdict = tool(4, "check_citation", **citation)
        server.stdin.close()
    print("  holds", verdict["holds"], "gates", verdict["gates"],
          [item["check"] for item in verdict["findings"]])
    write(repo.parent, stage.replace(" ", "-") + ".json",
          json.dumps(verdict, indent=2) + "\n")
    checks = {item["check"] for item in verdict["findings"]}
    installed = next(dep["pin"] for dep in verdict["dependencies"] if dep["package"] == "registry")
    if (installed != citation["commit"]) != moved:
        raise SystemExit(f"Unexpected installed pin at {stage}")
    if (verdict["holds"] != (not moved and not drift) or verdict["gates"] != drift
            or ("external-citation-pin-moved" in checks) != moved
            or ("external-citation-span-drift" in checks) != drift):
        raise SystemExit(f"Unexpected citation verdict at {stage}")


def check_ask(repo, expected):
    clocks = json.loads(run(repo, "yidam", "due", "--format", "json"))["clocks"]
    clock = next(c for c in clocks if c["id"] == "asks")
    print("  asks", clock["state"], clock.get("subjects", []))
    if clock["state"] != expected:
        raise SystemExit(f"Expected asks to be {expected}")


MEMO = ".yidam/briefs/coverage.yml"
REQUEST = "The review concerns Canyon Outlet."
UNRESOLVED = "The identity of the other station remains unknown."
HOLD = "Flag the earlier rows for review."
EXCLUDE = "Exclude the earlier rows from the Canyon Outlet comparison."


def briefing_node(repo, pin, quote, advice):
    write(repo, FILE, station(f"{REQUEST} [verified]\n\n  {advice} [inference]\n\n"
                              f"  {UNRESOLVED} [open]") + f"""cites:
  - package: analysis
    node: {NODE}
    commit: {pin}
    tag: inference
    span: {quote}
""")


def memo(repo, advice, reach="attributed", *, include_open=False):
    spans = [REQUEST] if advice == REQUEST else [REQUEST, advice]
    if include_open:
        spans.append(UNRESOLVED)
    write(repo, MEMO, f"claim: {advice}\nreach: {reach}\ncites:\n" +
          "".join(f"  - node: {NODE}\n    span: {span}\n" for span in spans))


def check_memo(repo, stage, tier, error=None):
    report = run(repo, "yidam", "derive", "check", "--format", "json",
                 expect=1 if error else 0)
    write(repo.parent, stage + ".json", report + "\n")
    item, = json.loads(report)["derivations"]
    checks = [finding["check"] for finding in item["findings"]]
    print(f"  {stage}: {item['reach']} / {item['tier']} / {checks or 'pass'}")
    if item["tier"] != tier or (error and error not in checks):
        raise SystemExit(f"Unexpected memo result at {stage}")


def trace_memo(brief, ref):
    """Follow the lab's single citation per node, always reading the historical lock."""
    def read(repo, sha, path):
        return git(repo, "show", f"{sha}:{path}")

    head = git(brief, "rev-parse", ref)
    trace = {"memo": read(brief, head, MEMO), "steps": []}
    repo = brief
    for package in ("analysis", "registry", None):
        node = read(repo, head, FILE)
        step = {"repository": repo.name, "commit": head, "node": node,
                "log": read(repo, head, ".yidam/catalog/log.md")}
        trace["steps"].append(step)
        if package is None:
            break
        # These fixtures use single-line spans and one package per lock.
        lock = read(repo, head, ".yidam/tonpa/tonpa.lock")
        rev = next(line.split('"')[1] for line in lock.splitlines() if line.startswith("rev = "))
        if f"package: {package}\n" not in node or f"commit: {rev}\n" not in node:
            raise SystemExit(f"The citation in {repo.name} disagrees with its lock")
        quote = node.split("    span: ", 1)[1]
        repo, head = brief.parent / package, rev
        if quote not in read(repo, head, FILE).split("links:")[0]:
            raise SystemExit(f"Missing quoted statement in {package} at {rev}")
    write(brief.parent, ref + "-trace.json", json.dumps(trace, indent=2) + "\n")
    print(ref, " -> ".join(f"{s['repository']}@{s['commit'][:8]}" for s in trace["steps"]))


def replay_chain(analysis):
    # The producer's later commits already exist. Reconstruct the original reading by SHA.
    brief = analysis.parent / "briefing"
    init(brief, REQUEST)
    write(brief, ".yidam/config.toml", '[derive]\npaths = [".yidam/briefs/*.yml"]\n')
    old = git(analysis, "rev-parse", "disputed")
    run(brief, "yidam", "tonpa", "add", "../analysis@" + old, "--name", "analysis")
    briefing_node(brief, old, "Our installation log puts the earlier rows in doubt.", HOLD)
    memo(brief, HOLD)
    commit(brief, "genesis: flag the disputed readings in an attributed memo", "flagged")
    run(brief, "yidam", "lint")
    check_memo(brief, "original-memo", "inference")
    memo(brief, REQUEST, "public")
    check_memo(brief, "request-only", "verified")
    memo(brief, HOLD, "public")
    check_memo(brief, "public-trial", "inference", "derive-beyond-reach")
    memo(brief, HOLD, include_open=True)
    check_memo(brief, "open-trial", "open", "derive-beyond-reach")
    memo(brief, HOLD, "internal", include_open=True)
    check_memo(brief, "internal-trial", "open")
    memo(brief, HOLD)

    git(brief, "switch", "-qc", "phase/review")
    run(brief, "yidam", "tonpa", "update", "analysis")
    failed = run(brief, "yidam", "lint", "--format", "json", expect=1)
    write(brief.parent, "briefing-lint.json", failed + "\n")
    broken = {check["id"] for check in json.loads(failed)["checks"] if check["violations"]}
    if "external-citation-span-drift" not in broken:
        raise SystemExit("Expected the old analysis quote to fail")
    check_memo(brief, "repinned-memo", "inference")
    new = git(analysis, "rev-parse", "HEAD")
    briefing_node(brief, new, "Exclude earlier rows from this station.", EXCLUDE)
    run(brief, "yidam", "lint")
    check_memo(brief, "stale-memo", "verified", "derive-span-drift")
    memo(brief, EXCLUDE)
    check_memo(brief, "revised-memo", "inference")
    commit(brief, "revise: replace the review flag with a scoped exclusion", "excluded")
    git(brief, "switch", "-q", "main")
    git(brief, "merge", "--no-ff", "-m", "phase: reconcile the memo with corrected attribution",
        "phase/review")
    git(brief, "branch", "-d", "phase/review")
    for ref in ("flagged", "excluded"):
        trace_memo(brief, ref)
    print("Trace the memo from:", brief)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--chain", action="store_true", help="trace an attributed memo through three repositories")
    args = parser.parse_args()
    for key in list(os.environ):
        if key.startswith("GIT_") or key == "YIDAM_ROOT":
            del os.environ[key]
    if not shutil.which("git") or not shutil.which("yidam"):
        raise SystemExit("Install Git and yidam on PATH first.")
    root = Path(tempfile.mkdtemp(prefix="yidam-citations-"))
    print("Lab directory:", root, flush=True)
    up, local = root / "registry", root / "analysis"
    init(up, FIRST)
    write(up, FILE, station(FIRST + " [verified]"))
    first = commit(up, "genesis: publish the initial coverage record", "edition-1")
    init(local, "Installation was after the regulation change.")
    write(local, ".yidam/config.toml", "[due]\nasks_after = 0\n")
    write(local, FILE, station("Our log dates installation after the change. [verified]"))
    commit(local, "genesis: record local installation evidence", "local-only")
    run(local, "yidam", "tonpa", "add", "../registry@" + first, "--name", "registry")
    citation = dict(package="registry", node=NODE, commit=first, tag="verified", span=FIRST)
    inspect(local, "first read", citation, FIRST)
    record_review(local, first, first, FIRST)
    commit(local, "open: dispute coverage and ask who owns the earlier rows", "disputed")
    run(local, "yidam", "lint")

    git(local, "switch", "-qc", "phase/registry")
    write(up, FILE, station(FIRST + " [verified]\n\n  Archive review is under way. [open]"))
    commit(up, "open: flag the pending archive review", "edition-2")
    inspect(local, "upstream moved", citation, FIRST)
    run(local, "yidam", "tonpa", "update", "registry")
    commit(local, "refresh: examine the registry review notice", "notice")
    inspect(local, "notice", citation, FIRST, moved=True)
    run(local, "yidam", "lint")
    check_ask(local, "due")

    init_log = (up / ".yidam/catalog/log.md").read_text(encoding="utf-8")
    write(up, ".yidam/catalog/log.md", init_log.replace(FIRST, CORRECTED))
    write(up, FILE, station(CORRECTED + " [verified]"))
    last = commit(up, "revise: reassign the earlier rows to another station", "edition-3")
    run(local, "yidam", "tonpa", "update", "registry")
    inspect(local, "correction", citation, CORRECTED, moved=True, drift=True)
    run(local, "yidam", "lint", expect=1)
    record_review(local, first, last, CORRECTED)
    inspect(local, "reviewed", dict(citation, commit=last, span=CORRECTED), CORRECTED)
    run(local, "yidam", "graph-check")
    run(local, "yidam", "lint")
    commit(local, "close: the registry now identifies the earlier rows as foreign", "answered")
    git(local, "switch", "-q", "main")
    git(local, "merge", "--no-ff", "-m", "phase: reconcile the registry with local evidence",
        "phase/registry")
    git(local, "branch", "-d", "phase/registry")
    check_ask(local, "ok")
    print(run(local, "yidam", "tonpa", "verify"))
    print("Explore the consumer:", local)
    if args.chain:
        replay_chain(local)


if __name__ == "__main__":
    main()
