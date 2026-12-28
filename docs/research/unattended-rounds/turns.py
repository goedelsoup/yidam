#!/usr/bin/env python3
"""Count what a person typed between two commits, by kind. Prints counts and never the text.

Reads Claude Code's local transcripts for the corpus and its worktrees. Writes nothing. Claude Code
deletes old transcripts, so run it soon after a window closes. Work done in another host is not seen.
"""

import argparse
import collections
import datetime
import json
import pathlib
import re
import subprocess

LAND = r"^/?(push|merge|land|settle|commit|pr\b|open a pr|create a pr|ff\b|fast-forward)"
CONTINUE = (
    r"^(continue|keep going|go on|carry on|next|resume|another round|what'?s next|what next|what else"
    r"|what can we)|(keep|continue|proceed|resume).{0,24}rounds?\b"
)
CHOOSE = (
    r"^((all )?(as )?recommended|yes|ok\b|sure|approved?|do (it|that|both|all|\d)|go ahead|both\b"
    r"|adopt|not now|no\b|leave it|proceed|\(?[a-d1-9]\)?(\W|$))"
)
KINDS = ["continue", "land", "choose", "other"]


def kind(text):
    t = " ".join(text.lower().split())
    if "create-pr-command" in t or (re.search(LAND, t) and len(t) < 170):
        return "land"
    if re.search(CONTINUE, t):
        return "continue"
    if re.search(CHOOSE, t):
        return "choose"
    return "other"


def git(repo, *args):
    return subprocess.run(
        ["git", "-C", str(repo), *args], check=True, capture_output=True, text=True
    ).stdout.strip()


def messages(repo, since):
    """(time, text) of each message a person sent, once each: a resumed session repeats its past."""
    slug = re.sub(r"[^A-Za-z0-9]", "-", str(pathlib.Path(repo).resolve()))
    home = pathlib.Path.home() / ".claude" / "projects"
    found = set()
    for d in [home / slug, *home.glob(slug + "--claude-worktrees-*")]:
        for f in d.glob("*.jsonl"):
            if f.stat().st_mtime < since:
                continue
            with open(f, errors="replace") as lines:
                for line in lines:
                    if '"human"' not in line:
                        continue
                    try:
                        m = json.loads(line)
                    except json.JSONDecodeError:
                        continue
                    if m.get("type") != "user" or (m.get("origin") or {}).get("kind") != "human":
                        continue
                    c = m["message"]["content"]
                    if isinstance(c, list):
                        c = "\n".join(b.get("text", "") for b in c if b.get("type") == "text")
                    c = re.sub(r"<system-reminder>.*?</system-reminder>", "", c, flags=re.S).strip()
                    at = datetime.datetime.fromisoformat(m["timestamp"].replace("Z", "+00:00"))
                    found.add((at.timestamp(), c))
    return sorted(found)


def main():
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--repo", required=True)
    p.add_argument("--arm", action="append", required=True, metavar="NAME=A..B")
    a = p.parse_args()
    arms = []
    for spec in a.arm:
        m = re.fullmatch(r"([\w-]+)=(.+?)\.\.(.+)", spec)
        if not m:
            p.error(f"--arm wants name=A..B, not {spec!r}")
        name, start, end = m.groups()
        t0, t1 = (int(git(a.repo, "log", "-1", "--format=%ct", c)) for c in (start, end))
        subjects = git(a.repo, "log", "--merges", "--format=%s", f"{start}..{end}").splitlines()
        arms.append((name, t0, t1, sum(s.startswith("phase:") for s in subjects)))
    all_messages = messages(a.repo, min(t0 for _, t0, _, _ in arms))
    oldest = all_messages[0][0] if all_messages else None
    print("arm".ljust(12), *(k.rjust(9) for k in KINDS), "total".rjust(7), "phases".rjust(7), " per phase")
    for name, t0, t1, phases in arms:
        c = collections.Counter(kind(text) for at, text in all_messages if t0 < at <= t1)
        total = sum(c.values())
        ratio = f"{total / phases:.2f}" if phases else "n/a"
        note = "  (no transcripts from its start)" if oldest is None or oldest > t0 + 86400 else ""
        print(name.ljust(12), *(str(c[k]).rjust(9) for k in KINDS), str(total).rjust(7), str(phases).rjust(7), ratio.rjust(10) + note)


if __name__ == "__main__":
    main()
