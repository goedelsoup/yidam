### A corpus below the top of its repository has its history back

**Reports change for a corpus in a subdirectory of its git repository (#2826).** Several commands
found no history for such a corpus, or read the files of another corpus at the top. They now report
what they report for a corpus at the top:

- `replay` has its points.
- `lint` dates an orphan and an open question. A finding can therefore reach
  `[lint] escalate_after`, and fail a gate that passed. `lint` also reads the catalog's dates, the
  seats' branches and the commits resolutions landed in.
- `due` reads the ontology, question, catalog and superseded clocks. It counts the commits that
  changed a pinned file, where it said 0.
- `due`, `status` and `phases` see a `phase/` or `rigpa/` branch that is in flight. They called it
  rewritten, so `due` said that nothing was in flight.
- `status` counts expired sources, and `fit` says how long a relationship has gone undeclared.
- `practice` and `score` read the kuten each commit held.
- `[object] paths` are matched from the corpus root.

If a gate fails after the upgrade, `yidam lint` names each finding.

A corpus at the top of its repository reads as before.
