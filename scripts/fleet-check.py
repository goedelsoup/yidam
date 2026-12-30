#!/usr/bin/env python3
"""Run the last released CLI and a candidate over real derived repositories, and compare.

    mise run fleet-check [--base VERSION|PATH] [--candidate PATH] [--expect ID ...]

Every corpus in this repository was written for its tests. The repositories people work in are
larger, older and untidier, and most are private, so no gate here can hold them. This reads
their paths from a manifest that is never committed and asks one question of each: does the
candidate say anything the release did not?

The manifest is `.local/fleet.txt` (`.local/` is ignored): one path per line, `#` for a comment.
Each repository is cloned into a temporary directory once per binary, so nothing is written to
the original and neither run sees what the other left. A clone holds committed `HEAD` only.

What fails the check, unless it is explained:
  - a command's exit code changed, or the candidate timed out
  - a lint check that both binaries have reports different nodes
  - a check only one binary has reports anything
  - a command wrote to the working tree

A lint change is explained by an upgrade note that names the check id in backticks: one staged in
`.changes/upgrading/`, or one filed under a release after the base, in `docs/upgrading.md` or a page
older releases moved to. Anything can be explained by `--expect`, given a check id or a command as this script prints it.

Output that differs with no change of verdict, and a slower candidate, are totalled at the end and
do not fail. A repository is named by its line in the manifest unless `--names` is given, and only check
ids, field names and counts are printed, so a report can be pasted into a public issue. The full
output of both binaries is kept under `.local/fleet-check/` for reading here.

Exit: 0 nothing unexplained, 1 something is, 2 the comparison could not be made.
Standard library only, and Python 3.9: it runs under the interpreter macOS ships.
"""

import argparse
import collections
import concurrent.futures
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.dont_write_bytecode = True  # Nothing beside the scripts but the scripts.
from upgrade_sections import Unclosed, sections  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
ANCHOR = "<!-- file-upgrade-notes: new release sections go below this line -->"

# Read-only commands, each over the whole corpus. `{out}` is a path outside the clone.
COMMANDS = [
    "graph-check --format json",
    "lint --format json",
    "status --format json",
    "open-questions --format json",
    "claims --format json",
    "phases --format json",
    "due --format json",
    "doctor --format json",
    "regen --check",
    "export --format rdf --out {out}",
    "export --format graphml --out {out}",
]
LINT = "lint"
DOCTOR = "doctor"

# The report's own account of which binary wrote it and where. They always differ.
IDENTITY = ("yidam", "root")

# `export --format rdf` stamps when it ran, in Turtle and in JSON-LD.
GENERATED = re.compile(r'(generatedAtTime[^Z]{0,120}?)\d{4}-\d\d-\d\dT[\d:.]+Z')

TIMED_OUT = "timeout"


class CannotCompare(Exception):
    """The run cannot answer the question, which is not the same as answering no.

    `detail` may name a repository, so it is printed only where names are.
    """

    def __init__(self, reason, detail=""):
        super().__init__(reason)
        self.detail = detail


def label(command):
    """How a command is printed, and what `--expect` takes: `export rdf`, `regen`, `lint`."""
    words = command.split()
    return " ".join([words[0]] + (words[2:3] if words[0] == "export" else []))


def environment(cache):
    env = {k: v for k, v in os.environ.items() if not k.startswith(("AWS_", "YIDAM_", "GIT_"))}
    # A clone must not wait on a password, fetch large files or share a cache between binaries.
    env.update(GIT_TERMINAL_PROMPT="0", GIT_LFS_SKIP_SMUDGE="1", YIDAM_CACHE_DIR=str(cache))
    return env


def git(args, env):
    done = subprocess.run(["git"] + args, env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True)
    if done.returncode != 0:
        raise CannotCompare("git could not clone or read it", done.stderr.strip())
    return done.stdout


def sweep(binary, commit, repo, scratch, keep, timeout):
    """Every command's exit code, time and normalised output, from one binary over one clone."""
    clone, exports = scratch / "corpus", scratch / "exports"
    exports.mkdir(parents=True)
    keep.mkdir(parents=True)
    env = environment(scratch / "cache")
    git(["clone", "--quiet", "--shared", str(repo), str(clone)], env)

    def plain(text):
        text = text.replace(str(clone.resolve()), "<corpus>").replace(str(scratch), "<scratch>")
        text = re.sub(rf"\b(\d+\.\d+\.\d+ \()?{commit}\b", "<binary>", text)
        return GENERATED.sub(r"\1<now>", text)

    results = {}
    for command in COMMANDS:
        name = label(command)
        slug = name.replace(" ", "-")
        args = [a.format(out=exports / slug) for a in command.split()]
        started = time.monotonic()
        try:
            done = subprocess.run(
                [str(binary)] + args, cwd=clone, env=env, stdin=subprocess.DEVNULL,
                capture_output=True, timeout=timeout,
            )
            code, out, err = done.returncode, done.stdout, done.stderr
        except subprocess.TimeoutExpired as expired:
            code, out, err = TIMED_OUT, expired.stdout or b"", expired.stderr or b""
        took = time.monotonic() - started
        out = plain(out.decode("utf-8", "replace"))
        (keep / f"{slug}.out").write_text(out)
        (keep / f"{slug}.err").write_text(plain(err.decode("utf-8", "replace")))
        written = {p.name: plain(p.read_text("utf-8", "replace")) for p in sorted(exports.glob(slug + "*")) if p.is_file()}
        results[name] = {"code": code, "secs": took, "out": out, "files": written}
        dirt = git(["-C", str(clone), "status", "--porcelain"], env)
        if dirt:
            results[name]["wrote"] = len(dirt.splitlines())
            break  # What follows would be reading this command's leavings.
    return results


def findings(result):
    """Check id -> how many times each node is reported, for one `lint --format json`."""
    try:
        checks = json.loads(result["out"])["checks"]
        found = {
            c["id"]: collections.Counter(
                (v["node"], (v.get("span") or {}).get("line"), v["severity"]) for v in c["violations"]
            )
            for c in checks
        }
    except (ValueError, KeyError, TypeError) as error:
        raise CannotCompare(f"lint did not print the report this reads: {error!r}") from error
    if not found:
        raise CannotCompare("lint's report lists no checks")
    return found


def differing_fields(old, new):
    """The top-level report fields that differ, or None where either side is not a report."""
    try:
        old, new = json.loads(old), json.loads(new)
    except ValueError:
        return None
    if not (isinstance(old, dict) and isinstance(new, dict)):
        return None
    return sorted(k for k in {**old, **new} if k not in IDENTITY and old.get(k) != new.get(k))


def verdicts(result):
    """Doctor's check -> its verdict. The details name the binary, so they are not compared."""
    try:
        return {c["id"]: c["verdict"] for c in json.loads(result["out"])["checks"]}
    except (ValueError, KeyError, TypeError) as error:
        raise CannotCompare(f"doctor did not print the report this reads: {error!r}") from error


def compare(old, new):
    """(changes, remarks). A change is (id that explains it, what to print)."""
    changes, remarks = [], []
    for command in COMMANDS:
        name = label(command)
        if name not in old or name not in new:
            continue  # A run stopped at a command that wrote; that is already reported.
        was, now = old[name], new[name]
        for side, result in (("base", was), ("candidate", now)):
            if "wrote" in result:
                changes.append((name, f"{name}: the {side} wrote {result['wrote']} path(s) to the working tree"))
        if was["code"] != now["code"]:
            changes.append((name, f"{name}: exit {was['code']} -> {now['code']}"))
        elif now["code"] == TIMED_OUT:
            changes.append((name, f"{name}: both timed out, so nothing was compared"))
        if TIMED_OUT in (was["code"], now["code"]):
            continue
        if name == LINT:
            before, after = findings(was), findings(now)
            for check in sorted({**before, **after}):
                gained = sum((after.get(check, collections.Counter()) - before.get(check, collections.Counter())).values())
                lost = sum((before.get(check, collections.Counter()) - after.get(check, collections.Counter())).values())
                if gained or lost:
                    where = "" if check in before and check in after else (
                        " (new check)" if check in after else " (check removed)")
                    changes.append((check, f"lint {check}{where}: +{gained} -{lost}"))
        elif name == DOCTOR:
            before, after = verdicts(was), verdicts(now)
            for check in sorted({**before, **after}):
                if before.get(check) != after.get(check):
                    remarks.append(f"doctor {check}: {before.get(check, 'absent')} -> {after.get(check, 'absent')}")
        elif was["files"] != now["files"]:
            remarks.append(f"{name}: the exported file differs")
        elif was["out"] != now["out"]:
            fields = differing_fields(was["out"], now["out"])
            if fields is None:
                remarks.append(f"{name}: output differs")
            elif fields:
                remarks.append(f"{name}: differs in {', '.join(fields)}")
        if now["secs"] > 2 * was["secs"] and now["secs"] - was["secs"] > 2:
            remarks.append(f"{name}: more than twice as slow")
    return changes, remarks


def noted_ids(base):
    """Every backticked word in the notes that ship after `base` -> the file that says it."""
    texts = {
        str(p.relative_to(ROOT)): p.read_text()
        for p in sorted((ROOT / ".changes/upgrading").glob("*.md")) if p.name != "README.md"
    }
    if ANCHOR not in (ROOT / "docs/upgrading.md").read_text():
        raise CannotCompare("docs/upgrading.md has lost the line its release sections go under")
    # Every page, because the base's own section may have moved off the first one (#2784).
    for page in sorted((ROOT / "docs").glob("upgrading*.md"), reverse=True):
        try:
            held = sections(page.read_text())[1]
        except Unclosed as unclosed:
            raise CannotCompare(f"{page.relative_to(ROOT)}: {unclosed}") from unclosed
        for tag, section in held:
            filed = re.match(r"cli/v(\d+)\.(\d+)\.(\d+)", tag)
            if filed and tuple(map(int, filed.groups())) > tuple(map(int, base.split("."))):
                name = str(page.relative_to(ROOT))
                texts[name] = texts.get(name, "") + section
    ids = {}
    for path, text in texts.items():
        for word in re.findall(r"`([a-z0-9-]+)`", text):
            ids.setdefault(word, path)
    return ids


def version(binary):
    done = subprocess.run([str(binary), "--version"], capture_output=True, text=True)
    found = re.match(r"yidam (\d+\.\d+\.\d+) \((\w+)\)", done.stdout)
    if done.returncode != 0 or not found:
        raise CannotCompare(f"{binary} --version did not name a yidam version and commit")
    return found.group(1), found.group(2)


def released(wanted):
    if wanted is None:
        tags = subprocess.run(
            ["git", "-C", str(ROOT), "tag", "--list", "cli/v*", "--merged", "HEAD", "--sort=-v:refname"],
            capture_output=True, text=True, check=True,
        ).stdout.split()
        if not tags:
            raise CannotCompare("no cli/v* tag is reachable from HEAD; fetch tags or pass --base")
        wanted = tags[0]
    if os.sep in wanted and not wanted.startswith("cli/v"):
        return Path(wanted).resolve()
    done = subprocess.run([str(ROOT / "scripts/released-cli.sh"), wanted], stdout=subprocess.PIPE, text=True)
    if done.returncode != 0:
        raise CannotCompare(f"the {wanted} release could not be fetched")
    return Path(done.stdout.strip())


def built():
    """This tree's binary. Release profile, as the released one is, so the times compare."""
    manifest = ROOT / "yidam/cli/Cargo.toml"
    done = subprocess.run(
        ["cargo", "build", "--release", "--locked", "--bin", "yidam", "--manifest-path", str(manifest),
         "--message-format", "json-render-diagnostics"],
        stdout=subprocess.PIPE, text=True,
    )
    if done.returncode != 0:
        raise CannotCompare("the candidate did not build")
    for line in reversed(done.stdout.splitlines()):
        executable = json.loads(line).get("executable")
        if executable:
            return Path(executable)
    raise CannotCompare("cargo named no executable")


def manifest_entries(path):
    if not path.is_file():
        raise CannotCompare(f"no manifest at {path}. Write one: a derived repository's path per line")
    entries = []
    for number, line in enumerate(path.read_text().splitlines(), 1):
        line = line.split("#", 1)[0].strip()
        if line:
            entries.append((number, (path.parent / Path(line).expanduser()).resolve()))
    if not entries:
        raise CannotCompare(f"{path} lists no repository")
    return entries


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--manifest", type=Path, default=ROOT / ".local/fleet.txt")
    parser.add_argument("--base", help="a released version, or a path to a binary (default: the last cli/v* tag)")
    parser.add_argument("--candidate", type=Path, help="a binary (default: build this tree)")
    parser.add_argument("--expect", action="append", default=[], metavar="ID", help="a check id or command whose change is intended")
    parser.add_argument("--names", action="store_true", help="print repository names instead of manifest lines")
    parser.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 4) // 4), help="repositories compared at once, two processes each")
    parser.add_argument("--timeout", type=float, default=120, help="seconds allowed to one command")
    parser.add_argument("--keep", type=Path, default=ROOT / ".local/fleet-check", help="where both binaries' output is kept")
    args = parser.parse_args()

    entries = manifest_entries(args.manifest)
    base = released(args.base)
    candidate = args.candidate.resolve() if args.candidate else built()
    (base_version, base_commit), (version_now, commit_now) = version(base), version(candidate)
    notes = noted_ids(base_version)
    print(f"base       {base_version} ({base_commit})\ncandidate  {version_now} ({commit_now})")
    print(f"{len(entries)} repositories, {len(COMMANDS)} commands\n", flush=True)

    # Only the two directories this script writes, so a mistyped --keep deletes nothing else.
    for side in ("base", "candidate"):
        shutil.rmtree(args.keep / side, ignore_errors=True)

    def one(entry):
        number, repo = entry
        slot = f"line-{number}"
        # Both sides at once, so each is timed under the load the other makes.
        with tempfile.TemporaryDirectory(prefix="yidam-fleet-") as scratch, \
                concurrent.futures.ThreadPoolExecutor(max_workers=2) as pair:
            runs = [
                pair.submit(sweep, binary, commit, repo, Path(scratch).resolve() / side, args.keep / side / slot, args.timeout)
                for side, binary, commit in (("base", base, base_commit), ("candidate", candidate, commit_now))
            ]
            sides = [run.result() for run in runs]
        return compare(*sides), [sum(r["secs"] for r in side.values()) for side in sides]

    unexplained, broken, unchanged, totals = 0, 0, 0, [0.0, 0.0]
    differs = collections.Counter()
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.jobs) as pool:
        futures = [(entry, pool.submit(one, entry)) for entry in entries]
        for (number, repo), future in futures:
            who = f"line {number}" + (f"  {repo}" if args.names else "")
            try:
                (changes, remarks), secs = future.result()
            except CannotCompare as error:
                broken += 1
                print(f"{who}\n  ERROR    {error}")
                if args.names and error.detail:
                    print(f"           {error.detail}")
                continue
            totals = [a + b for a, b in zip(totals, secs)]
            differs.update(remarks)
            if not changes:
                unchanged += 1
                continue
            print(who)
            for key, text in changes:
                if key in args.expect:
                    print(f"  expected {text}")
                elif text.startswith("lint ") and key in notes:
                    print(f"  noted    {text}  [{notes[key]}]")
                else:
                    unexplained += 1
                    print(f"  CHANGED  {text}")

    if differs:
        print("\nThe verdict is the same and the output is not:")
        for text, count in sorted(differs.items(), key=lambda item: (-item[1], item[0])):
            print(f"  {count:3} of {len(entries)}  {text}")
    print(f"\n{unchanged} of {len(entries)} repositories with no verdict changed; {unexplained} unexplained change(s); {broken} not compared")
    print(f"command time: base {totals[0]:.0f}s, candidate {totals[1]:.0f}s")
    if broken:
        return 2
    return 1 if unexplained else 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except CannotCompare as error:
        print(f"fleet-check: {error}", file=sys.stderr)
        sys.exit(2)
