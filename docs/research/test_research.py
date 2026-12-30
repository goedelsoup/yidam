"""Run with python3 -B docs/research/test_research.py."""
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

from objectives.report import evaluate, query

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE / "unattended-rounds"))
import pooled


class ResearchTests(unittest.TestCase):
    def test_published_audit(self):
        self.assertAlmostEqual(pooled.greater(*pooled.pool(pooled.A, pooled.B)), 0.9813, places=4)

    def test_direction_and_invalid_counts(self):
        self.assertAlmostEqual(pooled.greater(0, 2, 2, 2), 1 / 6)
        self.assertEqual(pooled.greater(2, 2, 0, 2), 1)
        for row in [(0, 0, 1, 2), (3, 2, 0, 2), (0, 2, -1, 2)]:
            with self.assertRaises(ValueError):
                pooled.pool(pooled.A, row)

    def test_intersection(self):
        spec = dict(id="test", question="Which?", cohort="all",
                    requires=[dict(name=q, met=q) for q in ("a", "b")])
        data = dict(all={"1", "2"}, a={"1", "3"}, b={"2"})
        run = lambda q: ("rule", data[q])
        result = evaluate(dict(objectives=[spec]), run)[0]
        self.assertEqual(result["structurally_complete"], 0)
        self.assertEqual(result["requirements"][0]["gaps"], ["2"])
        for entries in [[spec, spec], [dict(spec, requires=[])], [dict(spec, priority=1)]]:
            with self.assertRaises(ValueError):
                evaluate(dict(objectives=entries), run)
        with self.assertRaises(ValueError):
            evaluate(dict(objectives=[spec]), lambda q: (q, set()))
        with self.assertRaises(ValueError):
            query(None, 'rule~"wording"')

    def test_rulebook(self):
        with tempfile.TemporaryDirectory() as tmp:
            subprocess.run(["git", "init", "-q", tmp], check=True)
            shutil.copytree(HERE.parents[1] / "examples/rulebook/.yidam", Path(tmp) / ".yidam")
            raw = subprocess.check_output([sys.executable, HERE / "objectives/report.py",
                                           tmp, HERE / "objectives/rulebook.yml"])
            row, = json.loads(raw)
            self.assertEqual((row["structurally_complete"], row["subjects"]), (3, 4))
            self.assertEqual(row["requirements"][0]["gaps"], ["rule/effect-before-adoption.yml"])


if __name__ == "__main__":
    unittest.main()
