"""Read local, current-cohort objectives using the installed yidam query."""
import argparse
import json
from pathlib import Path
import re
import subprocess

import yaml


def query(repo, expression):
    if not isinstance(expression, str) or not expression.strip() or "~" in expression:
        raise ValueError("expected a nonempty structural query without similarity")
    raw = subprocess.check_output(
        ["yidam", "query", "--limit", "1000000", "--format", "json", "--", expression], cwd=repo
    )
    report = json.loads(raw)
    rows = report["results"]
    if report.get("rejected") or report["matched"] != len(rows):
        raise ValueError(f"rejected or truncated query: {expression}")
    classes = report["steps"][-1]["classes"]
    if len(classes) != 1 or any(row.get("origin") for row in rows):
        raise ValueError("expected one local destination class")
    return classes[0], {row["node"] for row in rows}


def evaluate(document, run):
    if not isinstance(document, dict) or set(document) != {"objectives"}:
        raise ValueError("expected objectives only")
    if not isinstance(document["objectives"], list):
        raise ValueError("expected a list of objectives")
    seen = set()
    reports = []
    for spec in document["objectives"]:
        if not isinstance(spec, dict) or set(spec) != {"id", "question", "cohort", "requires"}:
            raise ValueError("expected only id, question, cohort and requires")
        slug = spec["id"]
        if not isinstance(slug, str) or not re.fullmatch(r"[a-z0-9]+(-[a-z0-9]+)*", slug) or slug in seen:
            raise ValueError("expected a unique slug")
        seen.add(slug)
        if not isinstance(spec["question"], str) or not spec["question"].strip():
            raise ValueError("empty question")
        if not isinstance(spec["requires"], list) or not spec["requires"]:
            raise ValueError("expected at least one requirement")
        target, subjects = run(spec["cohort"])
        complete = subjects.copy()
        requirements = []
        for req in spec["requires"]:
            if not isinstance(req, dict) or set(req) != {"name", "met"}:
                raise ValueError("expected name and met")
            if not isinstance(req["name"], str) or not req["name"].strip():
                raise ValueError("empty requirement name")
            destination, met = run(req["met"])
            if destination != target:
                raise ValueError(f"{slug}: expected {target}, got {destination}")
            complete &= met
            requirements.append(dict(name=req["name"], met=len(subjects & met),
                                     gaps=sorted(subjects - met)))
        reports.append(dict(id=slug, question=spec["question"], subjects=len(subjects),
                            structurally_complete=len(complete), requirements=requirements))
    return reports


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repo", type=Path)
    parser.add_argument("declaration", type=Path)
    args = parser.parse_args()
    root = args.repo.resolve()
    if not (root / ".yidam/corpus").is_dir() or not (root / ".git").exists():
        parser.error("use a standalone corpus checkout, not a nested example")
    try:
        result = evaluate(yaml.safe_load(args.declaration.read_text()), lambda q: query(root, q))
    except (ValueError, yaml.YAMLError, OSError, subprocess.CalledProcessError) as exc:
        parser.error(str(exc))
    print(json.dumps(result, indent=2))
