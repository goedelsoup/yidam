### The released binary runs source-pack transforms and typed calculators

**Nothing to do, unless you built from source to get them (#2834).** The default build now
includes `source-transforms` and `calculators-gluon`. Every released binary carries both.
Each grows by 6.5 to 8.0 MB, by target.

What the released binary now does that it did not:

- `yidam source add` runs a pack's `describe`. A DOI's draft gets its name, date and description.
- A `describe` that names a further location is followed, so a DOI reaches its full text.
- `yidam source search` reads a search endpoint that answers XML or RSS.
- `yidam source check` admits each transform and runs it over its fixtures.
- `yidam catalog extract` takes the readings a pack's `extract` declares.
- `yidam run` invokes a calculator declared as `run = { gluon = "…" }`.
- `yidam intersect` evaluates a typed measure, where it reported `declined` before.

**What to do.** If you installed with `--features source-transforms` or
`--features calculators-gluon`, a released binary now serves. A corpus whose CI installs a
release starts checking its packs' transforms. A transform that was never checked can fail there.
A typed step that a released binary declined now runs under a bare `yidam run`.

To build without either, pass `--no-default-features` and name the features you want.
[Installation](installation.md#build-from-source-without-vector-read) shows the form.
[RFC-0048](rfcs/0048-source-packs.md#6-pure-gluon-transforms) has the measurement for each release target.
