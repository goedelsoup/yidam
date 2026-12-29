#!/usr/bin/env python3
"""Draw a blind audit sample of `[verified]` claims, or score one. See AUDIT.md.

Reads the corpus and writes only to --out. Needs git, tar, and `yidam` 0.32 or later on PATH.
"""

import argparse
import collections
import hashlib
import json
import pathlib
import random
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

ERRORS = {"overstated", "wrong", "unsupported"}
ASIDE = {"unreadable", "not-a-claim"}
VERDICTS = ERRORS | ASIDE | {"held"}


def git(repo, *args):
    return subprocess.run(
        ["git", "-C", str(repo), *args], check=True, capture_output=True, text=True
    ).stdout.strip()


def claims_at(repo, commit, yidam):
    """Every claim the corpus made at `commit`, read by `yidam claims` from a throwaway copy."""
    with tempfile.TemporaryDirectory() as tmp:
        archive = subprocess.run(
            ["git", "-C", str(repo), "archive", commit, ".yidam"], check=True, capture_output=True
        ).stdout
        subprocess.run(["tar", "-x", "-C", tmp], input=archive, check=True)
        subprocess.run(["git", "init", "-q", tmp], check=True)
        run = subprocess.run(
            [yidam, "claims", "--root", tmp, "--k", "100000000", "--format", "json"],
            capture_output=True,
            text=True,
        )
    if run.returncode != 0:
        sys.exit(f"yidam claims failed at {commit}: {run.stderr.strip()}")
    report = json.loads(run.stdout)
    if report["returned"] != report["total"]:
        sys.exit("yidam claims returned a partial list")
    # A claim that follows another can keep that one's tag at its front: "[open] The gauge is read."
    for c in report["claims"]:
        c["text"] = re.sub(r"^(\W*\[(verified|inference|open)\]`?\s*)+", "", c["text"] or "")
    return {(c["node"], c["text"], c["target"]): c for c in report["claims"]}


def results_at(repo, commit, node):
    """Each result file `node` cites, as it stood at `commit`. One that did not exist then is left out."""
    found = {}
    for name in sorted(set(re.findall(r"\bcomputed/([\w-]+(?:\.[\w-]+)+)", node))):
        path = f"{commit}:.yidam/computed/{name}"
        if subprocess.run(["git", "-C", str(repo), "cat-file", "-e", path], capture_output=True).returncode == 0:
            found[name] = git(repo, "show", path)
    return found


def pick(pool, n, rng):
    """`n` claims, one per node until nodes run out, so one long node cannot fill the sample."""
    pool = sorted(pool, key=lambda c: (c["node"], c["text"], c["target"] or ""))
    rng.shuffle(pool)
    seen, first, rest = set(), [], []
    for c in pool:
        (rest if c["node"] in seen else first).append(c)
        seen.add(c["node"])
    return (first + rest)[:n]


def draw(a):
    arms = collections.defaultdict(list)
    for spec in a.arm:
        m = re.fullmatch(r"([\w-]+)=(.+?)\.\.(.+)", spec)
        if not m:
            sys.exit(f"--arm wants name=A..B, not {spec!r}")
        name, start, end = m.groups()
        ends = [git(a.repo, "rev-parse", "--verify", f"{x}^{{commit}}") for x in (start, end)]
        if subprocess.run(["git", "-C", a.repo, "merge-base", "--is-ancestor", *ends]).returncode:
            sys.exit(f"{spec}: the first commit is not an ancestor of the second")
        arms[name].append(tuple(ends))
    if len(arms) != 2:
        sys.exit("give exactly two arms; repeat a name to add a range to it")
    out = pathlib.Path(a.out).resolve()
    if out.is_relative_to(pathlib.Path(a.repo).resolve()):
        sys.exit("--out must be outside the corpus")
    if (out / "key.json").exists():
        sys.exit(f"{out} already holds a draw")

    commits = sorted({c for ranges in arms.values() for r in ranges for c in r})
    with ThreadPoolExecutor(4) as pool:
        at = dict(zip(commits, pool.map(lambda c: claims_at(a.repo, c, a.yidam), commits)))

    rng = random.Random(hashlib.sha256(repr(sorted(arms.items())).encode()).hexdigest())
    rows, summary = [], {}
    for name in sorted(arms):
        new = {}
        for start, end in arms[name]:
            new.update({k: {**c, "end": end} for k, c in at[end].items() if k not in at[start]})
        tags = collections.Counter(c["standing"] for c in new.values())
        chosen = pick([c for c in new.values() if c["standing"] == "verified"], a.n, rng)
        checks = set(rng.sample(range(len(chosen)), min(5, len(chosen))))
        rows += [(name, c, i in checks) for i, c in enumerate(chosen)]
        summary[name] = {"new_claims": dict(sorted(tags.items())), "drawn": len(chosen)}
    rng.shuffle(rows)

    (out / "nodes").mkdir(parents=True, exist_ok=True)
    sheet = ["# Audit sheet", "", "Verdicts: held, overstated, wrong, unsupported, unreadable, not-a-claim.", ""]
    key = {}
    for i, (name, c, check) in enumerate(rows, 1):
        key[str(i)] = name
        node = git(a.repo, "show", f"{c['end']}:.yidam/corpus/{c['node']}.yml")
        (out / "nodes" / f"{i}.yml").write_text(node + "\n")
        results = results_at(a.repo, c["end"], node)
        for file, text in results.items():
            (out / "results" / str(i)).mkdir(parents=True, exist_ok=True)
            (out / "results" / str(i) / file).write_text(text + "\n")
        sheet += [f"## {i}{' (check)' if check else ''}", "", f"- node: {c['node']}, copied to nodes/{i}.yml"]
        if results:
            sheet.append(f"- result files, copied to results/{i}/: {', '.join(results)}")
        if c["relationship"]:
            sheet.append(f"- edge: {c['relationship']} -> {c['target']}")
        sheet += ["", f"> {c['text'] or '(the edge itself)'}", "", "verdict:", "passage:", "ruling:", ""]
    (out / "sheet.md").write_text("\n".join(sheet))
    (out / "key.json").write_text(json.dumps({"arms": key, "summary": summary}, indent=1))
    for name, s in summary.items():
        print(f"{name}: {s['drawn']} drawn. New claims by tag: {s['new_claims']}")
    print(f"wrote {out / 'sheet.md'} and {out / 'key.json'}")


def score(folder):
    folder = pathlib.Path(folder)
    key = json.loads((folder / "key.json").read_text())["arms"]
    counts = collections.defaultdict(collections.Counter)
    overturned = checked = 0
    missing = []
    for block in re.split(r"(?m)^## ", (folder / "sheet.md").read_text())[1:]:
        number = re.match(r"\d+", block).group()
        field = lambda f: (re.findall(rf"(?m)^{f}:[ \t]*(\S*)", block) or [""])[-1].lower()
        verdict, ruling = field("verdict"), field("ruling")
        bad = {x for x in (verdict, ruling) if x and x not in VERDICTS}
        if bad:
            sys.exit(f"claim {number}: not a verdict: {', '.join(sorted(bad))}")
        needs_ruling = "(check)" in block.splitlines()[0] or verdict != "held"
        if not verdict or (needs_ruling and not ruling):
            missing.append(number)
            continue
        if "(check)" in block.splitlines()[0]:
            checked += 1
            overturned += verdict == "held" and ruling in ERRORS
        counts[key[number]][ruling or verdict] += 1
    if missing:
        sys.exit(f"not finished: claim(s) {', '.join(missing)} need a verdict or a ruling")
    for name in sorted(counts):
        c = counts[name]
        read = sum(c.values()) - sum(c[x] for x in ASIDE)
        wrong = sum(c[e] for e in ERRORS)
        rate = f"{100 * wrong / read:.0f}%" if read else "n/a"
        print(f"{name}: {wrong} of {read} in error ({rate}). {dict(c)}")
    print(f"check: {overturned} of {checked} 'held' verdicts overturned" if checked else "no checks")
    if overturned >= 2:
        print("The agent's reading is not reliable enough to use. See AUDIT.md, step 3.")


def main():
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--repo", help="the corpus, which is only read")
    p.add_argument("--arm", action="append", default=[], metavar="NAME=A..B")
    p.add_argument("--out", help="a folder outside the corpus")
    p.add_argument("--n", type=int, default=40, help="claims per arm (default 40)")
    p.add_argument("--yidam", default="yidam", help="the binary to run")
    p.add_argument("--score", metavar="FOLDER", help="score a finished sheet instead")
    a = p.parse_args()
    if a.score:
        score(a.score)
    elif a.repo and a.arm and a.out:
        draw(a)
    else:
        p.error("give --repo, --arm and --out, or --score")


if __name__ == "__main__":
    main()
