### `cluster workflow` refuses a binding or a collation that is wrong on its own

**This affects a repository whose `.yidam/intersections/` holds a file `intersect check` refuses
(#2770).** `cluster workflow` used to write a step for it. The pod then failed on every run, and
stopped each step after it. Now the command exits 2 and prints no manifest, not even for the other
steps. This holds for a binding over a path dependency too, which is never a step.

The faults are the ones the file shows alone:

- It does not parse, or it has both `[subject]` and `[template]`.
- It names no layer or no seat, or gives two of them one name.
- A layer or a seat reads the corpus it is read against.
- A seat binds no class.
- One subject class is under two role classes.
- Properties are mapped for a class that is not bound.
- A `[[precedence]]` entry names no layer, or one layer twice.
- The `[[precedence]]` entries form a circle.

The command reads your working tree, and the pods clone the remote. So a draft you have not committed
stops the manifest too, though no pod would read it.

**What to do.** Run `yidam intersect check`, and fix the file it names. It stops at the first such
file, so repeat it until none is refused. A script that redirects the output should check the exit
code, because the shell leaves an empty file behind.

`intersect check`, `run` and `diff` now find two of these faults earlier: contradicting maps and a
bad `[[precedence]]` side. A binding that also names something gone used to exit 1. It now exits 2.

A workflow you already applied is unchanged. Its pod and its lander still refuse such a file.
See [Runs on a cluster](cluster-runs.md).
