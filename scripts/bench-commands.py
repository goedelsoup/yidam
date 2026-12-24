#!/usr/bin/env python3
"""Wall time, CPU time and peak memory of each command, over generated corpora.

    mise run bench-commands [--corpus NAME ...] [--command NAME ...] [--record]

`yidam bench --scaling --write` writes the corpora. Their sizes are rows of
`yidam/cli/src/cmd/bench/scaling.toml`, in sets: `table` (the default) is the five of #2684's
table, `schema` is its 2,000 classes with few edges declared, `size` has nodes of 5,900 characters, `history` puts one corpus behind 500
commits, and `journey` is what `scale_journey.rs` runs over. `--corpus` takes a set or one row.

Each command runs once, alone, in the order printed, over a corpus nothing else touches. `query`
is one hop, over the relationship that reaches the most nodes, and its result count is checked
against the graph the corpus was written from. A corpus with a history also gets `replay`, and
`between`: that query at each of the last five commits. `regen` runs last because it writes.
`--runs` repeats the others and reports the fastest, the run the machine disturbed least.

The figures of the last recorded run are in `yidam/cli/tests/goldens/bench/commands.json`, and
each cell prints its ratio to them. `--record` replaces the rows this run measured, each as it
finishes, and keeps the rest. A row with a failure in it is not recorded. Nothing fails on a
ratio: it is one machine's clock, and the bounds that fail a build are `scale_journey.rs`'s. A
ratio means something only on the machine named in the record.

CPU time is user and system together, and it and peak memory include any git the command ran.
On a busy machine read CPU time: with builds running beside it, one command's wall time has been
seen to move eightfold between runs that cost the same CPU.

Exit: 0 measured, 1 a command failed or gave the wrong answer, 2 the run could not be made.
Standard library only, and Python 3.9: it runs under the interpreter macOS ships.
"""

import argparse
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RECORD = ROOT / "yidam/cli/tests/goldens/bench/commands.json"
RELEASE = ROOT / "yidam/cli/target/release/yidam"

COMMANDS = ["status", "lint", "query", "show", "regen"]
# What reads commits and not only the tree. Run only where there are commits enough:
# `between` is the same query at each of the last five.
HISTORY = ["replay", "between"]


def argv(command, corpus):
    if command == "query":
        return ["query", corpus["query"]]
    if command == "between":
        return ["query", "--between", "HEAD~5..HEAD", corpus["query"]]
    if command == "show":
        return ["show", corpus["node"]]
    return [command]


def measure(yidam, args, cwd, timeout):
    """Run once. The three figures, the exit code (None if it was killed), and stdout."""
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        started = time.monotonic()
        child = subprocess.Popen([yidam, *args], cwd=cwd, stdout=out, stderr=err)
        killed = False
        while True:
            pid, status, usage = os.wait4(child.pid, os.WNOHANG)
            took = time.monotonic() - started
            if pid:
                break
            if took > timeout and not killed:
                child.kill()
                killed = True
            time.sleep(0.005)
        # Reaped here and not by `Popen`, which has no way to hand back the usage.
        child.returncode = os.WEXITSTATUS(status) if os.WIFEXITED(status) else -1
        # Bytes on macOS, KiB on Linux.
        peak = usage.ru_maxrss * (1 if sys.platform == "darwin" else 1024)
        out.seek(0)
        err.seek(0)
        text = out.read().decode("utf-8", "replace")
        if child.returncode:
            text += err.read().decode("utf-8", "replace")
        cost = {
            "seconds": round(took, 2),
            "cpu_seconds": round(usage.ru_utime + usage.ru_stime, 2),
            "peak_mb": round(peak / 1e6),
        }
        return cost, None if killed else child.returncode, text


def problem(command, corpus, code, text, timeout):
    """What was wrong with a run, or None."""
    if code is None:
        return "killed after {:.0f} s".format(timeout)
    if code:
        return "exited {}: {}".format(code, text.strip()[-300:])
    if command == "query":
        said = re.search(r"(\d+) result\(s\)", text)
        if not said or int(said.group(1)) != corpus["query_results"]:
            return "did not report {} result(s)".format(corpus["query_results"])
    return None


def machine():
    return {
        "system": platform.system(),
        "arch": platform.machine(),
        "cpus": os.cpu_count(),
    }


def table(title, rows, commands, recorded, field, show):
    head = ["Corpus"] + ["`{}`".format(c) for c in commands]
    lines = ["", title, "", "| " + " | ".join(head) + " |", "|" + "---|" * len(head)]
    for row in rows:
        cells = [
            "{name}: {nodes} nodes, {classes} classes, {sources} sources, "
            "{mean_node_chars} chars, {commits} commits".format(**row)
        ]
        before = recorded.get(row["name"], {}).get("commands", {})
        for command in commands:
            if command not in row["commands"]:
                cells.append("")
                continue
            got = row["commands"][command]
            if got is None:
                cells.append("failed")
                continue
            cell = show(got[field])
            old = before.get(command)
            if old and old[field]:
                cell += " ({:.2f}x)".format(got[field] / old[field])
            cells.append(cell)
        lines.append("| " + " | ".join(cells) + " |")
    return "\n".join(lines)


def main():
    p = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    p.add_argument("--corpus", action="append", metavar="NAME", help="a set or a corpus (default: table)")
    p.add_argument("--command", action="append", choices=COMMANDS + HISTORY, help="measure only this (repeatable)")
    p.add_argument("--yidam", default=str(RELEASE), help="the binary to measure (default: this tree's release build)")
    p.add_argument("--runs", type=int, default=1, help="runs of each command but `regen`; the fastest is reported")
    p.add_argument("--timeout", type=float, default=3600, help="seconds before a command is killed (default 3600)")
    p.add_argument("--record", action="store_true", help="write this run's rows into the record")
    p.add_argument("--record-file", type=Path, default=RECORD, help=argparse.SUPPRESS)
    p.add_argument("--dir", type=Path, help="write the corpora here and keep them")
    args = p.parse_args()

    if args.runs < 1:
        p.error("--runs takes at least 1")
    yidam = shutil.which(args.yidam)
    if not yidam:
        print("no binary at {}: build it, or name one with --yidam".format(args.yidam), file=sys.stderr)
        return 2
    yidam = os.path.abspath(yidam)
    # `regen` last, because it writes.
    order = COMMANDS[:-1] + HISTORY + COMMANDS[-1:]
    commands = [c for c in order if not args.command or c in args.command]
    if args.record and args.command:
        p.error("--record takes every command: a row with some of them missing is not a baseline")
    version = subprocess.run([yidam, "--version"], capture_output=True, text=True, check=True).stdout.strip()
    recorded = json.loads(args.record_file.read_text()) if args.record_file.exists() else {"corpora": []}
    before = {row["name"]: row for row in recorded["corpora"]}
    kept = dict(before)

    load = os.getloadavg()[0]
    print("{}\n{system} {arch}, {cpus} cpus, load {load:.1f}".format(version, load=load, **machine()))
    if load > (os.cpu_count() or 1):
        print("warning: this machine is busy, and these figures will be high", file=sys.stderr)

    rows, failures = [], []
    scratch = args.dir or Path(tempfile.mkdtemp(prefix="yidam-bench-"))
    try:
        for named in args.corpus or ["table"]:
            wrote = subprocess.run(
                [yidam, "bench", "--scaling", "--write", str(scratch.resolve()), "--corpus", named, "--format", "json"],
                stdout=subprocess.PIPE,
                text=True,
            )
            if wrote.returncode:
                return 2
            for corpus in json.loads(wrote.stdout)["corpora"]:
                cwd = corpus.pop("dir")
                print("\n{}".format(corpus["name"]), flush=True)
                corpus["commands"] = {}
                for command in commands:
                    if command in HISTORY and corpus["commits"] <= 5:
                        continue
                    best = None
                    for _ in range(1 if command == "regen" else args.runs):
                        run, code, text = measure(yidam, argv(command, corpus), cwd, args.timeout)
                        wrong = problem(command, corpus, code, text, args.timeout)
                        if wrong:
                            failures.append("{} over {} {}".format(command, corpus["name"], wrong))
                            best = None
                            break
                        run["stdout_bytes"] = len(text.encode())
                        if best is None or run["seconds"] < best["seconds"]:
                            best = run
                    corpus["commands"][command] = best
                    said = "failed" if best is None else "{seconds:8.2f} s {cpu_seconds:8.2f} s cpu {peak_mb:6d} MB".format(**best)
                    print("  {:8} {}".format(command, said), flush=True)
                rows.append(corpus)
                # Row by row, so a run stopped in its last hour keeps the ones it finished.
                if args.record and None not in corpus["commands"].values():
                    run = {"yidam": version, "load": round(load, 1), "runs": args.runs, **machine()}
                    kept[corpus["name"]] = {**corpus, "measured": run}
                    args.record_file.write_text(json.dumps({"corpora": list(kept.values())}, indent=2) + "\n")
                if not args.dir:
                    shutil.rmtree(cwd, ignore_errors=True)
    finally:
        if not args.dir:
            shutil.rmtree(scratch, ignore_errors=True)

    commands = [c for c in commands if any(c in row["commands"] for row in rows)]
    print(table("Wall time", rows, commands, before, "seconds", "{:.1f} s".format))
    print(table("CPU time", rows, commands, before, "cpu_seconds", "{:.1f} s".format))
    print(table("Peak memory", rows, commands, before, "peak_mb", "{} MB".format))

    if failures:
        print("\n" + "\n".join(failures), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
