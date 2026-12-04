# Repeated procedures

*Where a procedure goes once it has been written twice: a calculator, a domain function, a rule,
or a skill.*

A procedure that two derived repositories each wrote is evidence that it is general. It is not
evidence of what kind of thing it is. For a while a skill was the only home a repeated procedure
had, so everything repeated was filed as a skill. There are four homes now, and each holds a
different kind of thing. Decide what the procedure is before deciding where it goes.

## The four homes

Ask in this order, and stop at the first that fits.

| If it is | It goes in | What holds it |
|---|---|---|
| Arithmetic that does not depend on this corpus: values in, a value out | A function in a domain package, `.yidam/.vendor/domains/<domain>/`, written upstream | Parity fixtures, run in Rust, Python and TypeScript |
| A computation over this corpus: it reads nodes and writes figures or signals | A calculator in `.yidam/capabilities.toml`, run by `yidam run` | The run record of what it read and wrote, and `doctor` on its output |
| A rule every commit to the corpus must obey | A domain article in `.yidam/constitution/` at genesis, or a rule in `.yidam/policy/` after it | `yidam lint` |
| Judgment an agent exercises, which no function computes and no rule decides | A skill in `.yidam/skills/` | An agent following it |

The first three are held by something that runs. A skill is held only by being read, so it is
the home for what is left once the other three have taken their part.

The calculator is described under
[`.yidam/capabilities.toml`](directories.md#yidamcapabilitiestoml-yidamruns-and-yidamcomputed-optional),
including the typed arm for a calculator whose purity should be checked rather than promised.
A domain package is vendored only when `prelude_domains` names it; see
[`.yidam/.vendor/`](directories.md#yidamvendor). A domain article is written once, from a samudaya
augmentation, and is sealed by the genesis commit. A rule that arrives later goes in
[`.yidam/policy/`](directories.md#yidampolicy-optional).

## One procedure is usually several

Most repeated procedures split across the table. Real-dollar comparison is the worked case:

- **The arithmetic** is a nominal value times the ratio of two index values. It is the same in
  every corpus, so it is `deflate` in the economics domain.
- **The index and its alignment** are local. Which series, which month of it, which base year: a
  repository reporting on a fiscal year that ends on 30 June chooses June. Its own calculator
  reads those values and calls `deflate`.
- **The obligation** is a rule: a figure compared across periods is deflated first, and names its
  base year. That goes in an article or a policy rule, where `yidam lint` can refuse a claim that
  skips it.
- **What is left** may be a skill, for instance deciding when a break in the series means two
  periods should not be compared at all.

Filed whole as a skill, the arithmetic would be retyped by each agent that followed it, and the
obligation would hold only when someone remembered it.

## Two skills with one name

Two skills with the same name are not yet two copies of one procedure. Compare what each reads
and what it returns before comparing anything else. Two derived repositories each wrote a
`provenance-trace`. One follows a provision of a bill back through the bill's versions to the
version that introduced it, and returns a verdict on how tightly it is placed. The other follows
a figure from its node to the catalog entry and the digest of the file it came from. They share
a name and nothing else, and neither is a duplicate of the other.

## What goes upstream

- **A domain function** goes upstream: it is the part of a repeated procedure that every
  derivation can use unchanged. Name the inputs, the output, and the cases the two repositories
  agree on, which become its first fixtures.
- **A skill** goes upstream when both copies read and return the same things, and what is
  domain-specific in them is small. Send it marked `status: built`.
- **A calculator** stays local. It reads this corpus. What two repositories share in one is
  usually a domain function it calls.
- **A rule** stays local as an article or a policy rule. If every derivation needs it, it is a
  prelude norm, and asking for one is a report about the prelude: see
  [upstream.md](upstream.md).

File either of the first two with the `from:derived-skill` label and the derived-skill template,
which asks which of the four it is.
