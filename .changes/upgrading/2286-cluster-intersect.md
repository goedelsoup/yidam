### `cluster workflow` lands each intersection's record

**A regenerated workflow has one more step per binding in `.yidam/intersections/` (#2286).**
The step is `intersect/<name>`, after the last capability. It builds what `intersect run
<name> --land` builds. The lander commits it to the branch as `compute:`.

**What changes for you: nothing, until you regenerate the workflow.** Then a binding whose
dependencies are locked bundles lands its record on every run. Add the mapping `--land`
prints, so `derive check` holds it. A binding over a path dependency is not a step. The header
names it, and you keep landing it from a checkout.
