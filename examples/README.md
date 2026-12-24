# examples

*Worked corpora, for reading rather than for deriving from.*

This directory is **not** copied into a derived repository. `yidam clone` excludes it
deliberately: an example is a whole corpus, and a new repository should be born with its own
ontology rather than someone else's eight nodes. It is compiled into the binary instead, and
`yidam init --example <name>` writes one out on request.

| Example | Domain | Shows |
|---|---|---|
| [streamflow/](streamflow/) | Streamflow on regulated rivers | A three-class ontology, claim tags at all three tiers, a catalog source and what it does not answer, two decision records, and one domain skill |
| [property/](property/) | Title research on a parcel | A chain of title as a typed path, a rejected `owner` class, a gap the graph reports as a reasoned absence rather than as silence, and research notes and a bibliography that `import notes` and `source import` draft onto a branch |
| [journalism/](journalism/) | Investigative reporting on a company | Which findings rest on a single source, a rejected `allegation` class, and two vault audiences — a document the corpus may cite and may not host |
| [incidents/](incidents/) | Incident retrospectives | Which contributing factors recur and which remediations nobody verified, a rejected `root-cause` class, a **history** long enough for `replay` to show a slope, and two **asks** to `cloud-inventory` that leave a question owed in `cycle` |
| [cloud-inventory/](cloud-inventory/) | Cloud resources across GCP and AWS | An ontology offboarded to BigQuery and TextQL, two **warehouse feeds** that load Cloud Asset Inventory and AWS Config into it, a rejected per-cloud class split, one **calculator** that `yidam run` commits, and two **bindings**: one reads `fleet-controls`' rules against it, and one reads `fleet-controls` and `site-controls` together, with a `[[precedence]]` entry saying which ceiling it follows |
| [fleet-controls/](fleet-controls/) | An infrastructure ownership policy | Rules written against a **role** rather than any inventory — one control per rule form: a query, a Rego verdict and a gluon quantity — a ceiling the role declares as a **parameter** and a control holds, and fixtures that `intersect check` evaluates with no inventory installed. `cloud-inventory` binds the role and is read through it |
| [site-controls/](site-controls/) | A site's own custody rule | A second, smaller rule corpus in its own words: one role, one rule holding a lower limit, and its own formula. `cloud-inventory` reads it beside `fleet-controls` as a second layer |
| [genealogy/](genealogy/) | Family history from parish and census records | Two records that disagree about a birth year held as one `[open]` event rather than a field, a person node that carries nothing a record could contradict, and a **domain article with its Rego rule** sealed into the constitution at genesis, which `lint` tests and evaluates |
| [language-documentation/](language-documentation/) | Documenting Japanese from recorded sessions | **Multi-script content** — orthography, kana and romanization as three fields of one lexeme — consent recorded per session rather than per speaker, and an etymology left `[open]` because the corpus will not adopt a view on secondary authority |
| [obligations/](obligations/) | What a small organisation owes under the agreements it has signed | A **quotation** property checked against the signed text, whose bytes ship in an in-repository `file:vault`; an **interval** class where one counterparty may have one agreement in force at a time; an edge of **cardinality** exactly one; a `date` compared by order in a query; and a rejected `clause` class |
| [rulebook/](rulebook/) | A small association's standing rules, under amendment | A **sangha**: three electors on `ma/*` branches, their positions, one resolution on `rigpa/*` and the question it left open; two **domain articles with Rego rules**, one reading the sangha and one the corpus; wordings as intervals, asked both by the date they held and `--at` the meeting; and a rejected `vote` class |

## The pages are transcripts, and they are re-run

A walkthrough under [`docs/walkthroughs/`](../docs/walkthroughs/) is written as a session: a
`$ yidam …` line and the output it produced against the example it links. Every one of those
is executed against a fresh copy of the corpus and diffed, so a page cannot go on claiming an
answer the corpus stopped giving. One `graph-check` count already had: the commit that added a
twelfth instance to `journalism/` left the page saying eleven, and the whole suite was green
until this gate ran.

Two consequences worth knowing before editing either side:

- **Change a corpus and the page goes red.** That is the gate working. Re-run it with
  `UPDATE_GOLDENS=1 cargo test --manifest-path yidam/cli/Cargo.toml --test suite
  walkthrough_transcripts::` and read the diff; it rewrites the blocks from a fresh run and
  leaves alone any that differ only in a commit sha.
- **A page with no corpus may carry no `console` block.** The museum-provenance walkthrough
  is still a sketch: it teaches from `samudaya/examples/`, which is markdown rather than a
  corpus, so there is nothing to run and a transcript there would be an unchecked claim by
  construction. Use a `text` fence.

**An example read in place has no identity of its own.** Each of these is a corpus inside
*this* repository, so `git rev-parse --show-toplevel` from one answers with yidam. The corpus's
first commit is therefore not readable from where it sits, and `yidam export --format rdf`
refuses rather than naming all four with yidam's genesis commit — which is what it used to do,
minting one `owl:Ontology` subject for four different corpora (#792). Write it out with
`yidam init --example <name>`, which commits it exactly as the walkthrough gate does, and it
exports normally. Every other
format works in place.

An example that needs its own commit history — because the page asks a question with `--at` or
`replay` — ships a `history.toml`, and the gate builds the repository from it one commit at a
time. `property/`, `incidents/`, `obligations/` and `rulebook/` do; the others get a single genesis
commit. `rulebook/`'s is not a line: its manifest also names the branch an entry lands on and the
branch it merges, and says so at the top.

## Why these exist rather than a link to a real repository

Of the derived repositories that actually run, two are private and one deliberately so. The
third is public and is the **divergence canary** — the corpus upstream reports measure
against. A canary is by definition the repository that violates things, which is not what a
newcomer should be shown as the model.

So the teaching examples are purpose-built and live here, where they can be shaped for
teaching and where this repository's own gates cover them. An example that has drifted is
worse than no example, because it is read as authoritative and copied.

## Adding one

Commit a directory under `examples/` containing a `.yidam/`. Nothing else: the gates
**discover** their subjects from `git ls-files` rather than naming them, so a new corpus is
covered the moment it is tracked, and one that is present but unstaged fails
`every_example_on_disk_is_discovered` rather than being quietly skipped.

| Gate | Requires |
|---|---|
| `yidam/cli/tests/suite/example_corpus.rs` | `graph-check` clean, `lint` at **zero findings at every severity**, at least one open question, a catalog entry, two decision records, a skill, and at least two classes — with the class count `graph-check` reports matching the `*.ont.yml` files the corpus ships |
| `yidam/cli/tests/gates/class_schemas.rs` | every instance validates against its own compiled class schema, and each schema requires exactly what its ontology declares required |
| `yidam/cli/tests/suite/walkthrough_transcripts.rs` | every `$ yidam …` block on the walkthrough page that links this example still produces what the page records |

Both files keep a few tests pinned to `streamflow` on purpose, and say so where they are
defined: those are regression tests and compiler-behaviour tests that know one corpus's edge
shape, not checks an example has to pass.

## Reading one

An example is a repository. The binary carries every one of them, so no clone of the template
is needed: `yidam init --example <name>` writes one into an empty repository and commits it
the way the gates here do, `history.toml` included (#2271).

```sh
git init -q streamflow && cd streamflow
yidam init --example streamflow
yidam graph-check
yidam lint
yidam open-questions
```

Running the binary inside this directory instead finds *yidam*, because `yidam` locates a
repository with `git rev-parse --show-toplevel`, and yidam is not a corpus.
`walkthrough_transcripts.rs` holds what `--example` writes equal to what its gate builds, so
the corpus a reader writes is the one the pages were checked against.

[quickstart.md](../docs/quickstart.md) walks through this and then breaks it on purpose.

## The published pages

The docs build writes each example into a repository of its own, the way above, and publishes
what `yidam export --format web` makes of it, at `corpora/<name>/` under the site
([`corpora.mjs`](../yidam/web/docs/scripts/corpora.mjs)). A new directory here with a
`.yidam/` in it is picked up without editing a list; it needs a link in quickstart §2, which
`docs_site.rs` asks for. A link to a page is written with the `main` address,
`https://goedelsoup.github.io/yidam/main/corpora/<name>/`, and each version of the site points it at its own copy.
