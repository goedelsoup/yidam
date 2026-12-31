"""Run the models through Dafny's Python backend. No SDK participates in generation."""

import argparse
import difflib
import json
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
FIXTURE = HERE.parent / "parity" / "dafny.json"

BLOCK = "  <!-- TEMPLATE:  explain this\t -->\n<!-- REGEN:  count\t-->\n  42  \n<!-- /REGEN -->"

PREFIX = "🪷 é <!-- REGEN: count-all --> 旧 <!-- /REGEN --> and <!-- REGEN: count -->2<!-- /REGEN -->."

# ScanFrom is line-oriented. For inline-only examples use the block scanner
# that supplies UpdateRegen's spans instead (see #3366).
LINES = [
    "",
    BLOCK,
    "<!-- REGEN: count\nsource: notes\n-->\nold\n<!-- /REGEN -->\n",
    "intro\n<!-- REGEN: count\nno arrow",
    "<!-- REGEN: count -->\nmissing close\n<!-- TEMPLATE: swallowed -->",
    "<!-- REGEN: first -->\n<!-- REGEN: second -->\nbody\n<!-- /REGEN -->",
]
INLINE = [
    "<!-- REGEN: count -->1<!-- /REGEN -->",
    PREFIX,
    "empty <!-- REGEN: count --><!-- /REGEN -->",
]


def examples(model, runtime):
    def string(value):
        return runtime.Seq(map(runtime.CodePoint, value))

    def text(value):
        return value.VerbatimString(False)

    def constructor(value):
        return value.__dafnystr__().split(".")[-1]

    def marker(value):
        if value.is_TemplateMarker:
            return dict(kind="Template", instruction=text(value.instruction))
        return dict(
            kind="Regen", command=text(value.command), content=text(value.content)
        )

    def scan(source, inline):
        s = string(source)
        blocks = model.RegenScan(s)
        spans = [
            dict(
                command=text(b.command),
                open=b.span.open_,
                body=b.span.body,
                close=b.span.close,
                inline=b.inline,
            )
            for b in blocks
        ]
        if inline:
            markers = [
                dict(
                    kind="Regen",
                    command=text(b.command),
                    content=text(model.Trim(s[b.span.body : b.span.close])),
                )
                for b in blocks
            ]
            faults = []
        else:
            result = model.ScanFrom(model.Lines(s), 0)
            parsed = model.ParseMarkers(s)
            if parsed != result.markers:
                raise ValueError(f"ParseMarkers and ScanFrom disagree on {source!r}")
            markers = [marker(m) for m in parsed]
            faults = [
                dict(command=text(f.command), line=f.line, fault=constructor(f.fault))
                for f in result.malformed
            ]
        return dict(source=source, markers=markers, malformed=faults, regen=spans)

    verbs = {text(v) for v in model.OperationalVerbs} | {
        text(v) for v in model.EpistemicVerbs
    }
    verbs.update(["unknown", "fixup", "FIX"])
    return {
        "commits": [
            dict(
                verb=v,
                kind=constructor(model.ClassifyVerb(string(v))),
                recognized=model.Recognized(string(v)),
            )
            for v in sorted(verbs)
        ],
        "scans": [scan(s, False) for s in LINES] + [scan(s, True) for s in INLINE],
        "updates": [
            dict(
                source=s,
                command="count",
                replacement="new",
                result=text(
                    model.UpdateRegen(string(s), string("count"), string("new"))
                ),
            )
            for s in [BLOCK, PREFIX]
        ],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--write", action="store_true", help="replace the checked-in fixture"
    )
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        # mise run verify already checked the models before this translation.
        subprocess.run(
            [
                "dafny",
                "translate",
                "py",
                "--include-runtime",
                "--no-verify",
                "--output",
                str(Path(tmp) / "model"),
                "graph.dfy",
                "migration.dfy",
            ],
            cwd=HERE,
            check=True,
        )
        sys.path.insert(0, str(Path(tmp) / "model-py"))
        import _dafny
        import Migration
        import YidamGraph
        import YidamLinks
        from link_examples import link_cases, migration_cases

        cases = examples(YidamGraph.default__, _dafny)
        cases["links"] = list(link_cases(YidamLinks, _dafny))
        cases["migrations"] = list(migration_cases(YidamLinks, Migration, _dafny))
    expected = json.dumps(cases, ensure_ascii=False, indent=2) + "\n"
    if args.write:
        FIXTURE.write_bytes(expected.encode())
    else:
        actual = FIXTURE.read_bytes().decode() if FIXTURE.exists() else ""
        if actual != expected:
            sys.stderr.writelines(
                difflib.unified_diff(
                    actual.splitlines(True),
                    expected.splitlines(True),
                    "parity/dafny.json",
                    "Dafny output",
                )
            )
            sys.exit(
                "Stale Dafny examples. Run python3 fixtures.py --write with Dafny on PATH."
            )


if __name__ == "__main__":
    main()
