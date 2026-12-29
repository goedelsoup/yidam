# Documentation style guide

Choose a tier by the reader’s task. Someone installing the CLI needs short steps.
Someone reading a design proposal needs the reasoning behind each choice.

Apply Tier 1 to the repository README’s setup instructions too. Keep the first command near the top.
Introduce the graph in plain English before the naming table. Link to a guide for the next task.

## The three tiers

| Tier | Pages | Sentence ceiling |
|---|---|---|
| **1 — strict** | Task pages: `index`, `guides`, `reference`, `quickstart`, `first-corpus-by-hand`, `connect-an-agent`, `installation`, `configuration`, `troubleshooting`, `editor-setup`, `upgrading` and its older pages, `mcp-server`, `artifact-vaults`, `sharing-derivations`, `cli-reference`, `cluster-runs`, `source-packs` | 20 words |
| **2 — moderate** | Chapters in **How yidam works** and reference pages: `visual-guide`, `inside-a-query`, `inside-retrieval`, `inside-a-proposal`, `agent-walkthrough`, `two-agents`, `when-agents-disagree`, `new-evidence`, `across-repositories`, `trace-a-claim`, `vocabulary`, `information-architecture`, `git-branch-model`, `bootstrap-flow`, `domain-computer`, `web-interface`, the Ontology group, the Governance group, the Quality group, `threat-model`, this page | 25 words |
| **3 — voice preserved** | Argument and narrative: `what-yidam-is`, `aesthetic-direction`, `contributing`, `versioning`, `walkthroughs/`, `research/`, `rfcs/` | none |

### Tier 1 — strict

The reader is executing something. Write so a sentence cannot be misread at speed.

- **One instruction per sentence.** A step that does two things is two sentences.
- **Use active verbs in the present tense.** Give instructions in the imperative, as in “Run `yidam doctor`.”
- **State what is true.** For example, “The vault stores the bytes. Git records their digest.”
- **Use one term per concept.** Keep the same noun throughout the task.
- **Twenty words.** Above that, split at the conjunction.

### Tier 2 — moderate

The reader is looking something up. Define terms precisely so task pages can use them consistently.

- Twenty-five words.
- Every domain noun the page introduces appears in [vocabulary](vocabulary.md), spelled the same
  way there and here.
- No term used more than fifty times across `docs/` may go undefined.

### Tier 3 — voice preserved

The reader is following an argument. Preserve the author’s rhythm, including em dashes, subordinate clauses and aphorisms.
The [aesthetic direction](aesthetic-direction.md) describes the voice as “serious, contemplative, precise”.

Fix only what is mechanically broken:

- List items that end without terminal punctuation, which glue into unreadable runs.
- Metadata blocks written as prose. An RFC's `Relates to:` is a list, one reference per line.
- Terminology that contradicts [vocabulary](vocabulary.md).

## Heading grammar

Headings are scanned, not read. Within a page type they take one grammatical form, chosen to
match how the page is used.

| Page type | Heading form | Example |
|---|---|---|
| Task | Verb-first — what the reader does | `Get the CLI`, `Watch the gate stop you` |
| Troubleshooting | Symptom-first — what the reader sees | `` `serve --mcp` returns `degraded` `` |
| Reference | The noun being looked up | `` `.yidam/config.toml` ``, `Environment variables` |
| Argument | Free — the register is the point | "Where `foundational_type` stops being a field" |

- **Nest headings one level at a time.** Start with `##` under the page title. Use `###` for a subsection.
  A skipped level breaks the outline even when the contents panel looks right.
- **Name the task or subject.** Put an evocative opening line in the first paragraph.

## Length bands

Bands are derived from the pages that already work, not imposed. A page far outside its band is
a signal to merge, split, or write more — not an automatic defect.

| Page type | Target |
|---|---|
| Entry / orientation | 800 – 1,600 words |
| Task | 1,200 – 2,600 words |
| Model / reference | 600 – 1,500 words |
| Ontology | 700 – 1,300 words |
| Governance | 400 – 900 words |
| Quality | 400 – 1,200 words |
| Walkthrough | 1,500 – 2,700 words |
| RFC | no cap — template compliance instead |

Before expanding a short page, check whether it already answers the reader’s question.
Split a long page when readers need separate starting points.

## Terminology

[Vocabulary](vocabulary.md) is the approved-terms list. One word carries one meaning and one part
of speech. Where English gives one word several senses, the vocabulary names each sense
separately and the docs use the qualified form.

The live case is **artifact**, which carries three distinct meanings in this corpus:

- **artifact** — bare, means the vault sense: bytes too large, too derived or too licensed for
  git.
- **artifact node** — a corpus node describing a thing produced or found in the domain.
- **knowledge artifact** — a derived repository as a whole.

Qualify *baseline* and *pin* when introducing them. A phase starts from a **baseline branch**.
A project accepts existing findings in a **lint baseline**.
A **template pin** selects inherited guidance. A **dependency pin** selects a revision of another corpus.

Use **evidence standing** for a claim’s confidence and **governance standing** for participation in a resolution.
Keep literal field names such as `standing` unchanged in examples and output.

## Tables of contents

Maintain the sidebar in `yidam/web/docs/astro.config.mjs`. The build checks it against the published pages in both directions.
Link to the relevant guide or reference section from GitHub. Keep the full contents list in the sidebar.

## Before you submit a change

1. Assign a new page a tier in `yidam/web/docs/scripts/check-prose.mjs`. Update the tier table above.
2. Check command names, defaults and exit codes against the CLI. Preserve tested examples and recorded output.
3. Run `node yidam/web/docs/scripts/check-prose.mjs` from the repository root.
   Split overlong sentences before updating the baseline.
4. Use `--update` to record a new page or lower a page’s allowance. The checker refuses to raise existing allowances.
   Review the diff in `prose-baseline.json`.
5. Run `mise run docs-test`. Preview the page and follow its next step from the reader’s starting point.

The prose check covers published Markdown pages. Review the repository README separately.
The check skips tables, code blocks and quotations when counting words. Review those by hand too.

## Anchors and links

Internal links are checked. `scripts/check-anchors.mjs` resolves every link to a page *and* to
the heading it names, so renaming a heading breaks any link that targets it. Rename headings
deliberately, and run `mise run docs-test` before pushing.

## Citing a line

A link may name lines in a file this repository owns:

```markdown
"the words the passage says" ([`checks.rs:12-19`](../checks.rs#L12-L19))
```

Four rules hold, and this gates all four:

```
cargo test --manifest-path yidam/cli/Cargo.toml --test gates -- line_citations::
```

**Quote the passage.** The quoted words go immediately beside the link. Put them before it in
quotation marks, after it behind a colon, or above it in a blockquote the link attributes.
Nothing may sit between the quote and the link but punctuation.

**A quoteless citation is weaker than it looks.** Without a symbol in its label, only its
existence can be checked, and it still resolves after sliding onto the wrong lines. A label that
names a symbol rather than restating the line numbers is checked: the cited lines must still say
that symbol. A citation with neither a quote nor a symbol is listed in
`yidam/cli/tests/goldens/unanchored-line-citations.txt`, and the gate holds that list exact.
Add a quote where the target is prose, and label the symbol where it is code.

**State the range twice.** The label says `checks.rs:12-19` and the fragment says `#L12-L19`. The
two are compared, so a repair must edit both.

**Stay in one section.** A range into Markdown may not run past the section it opens in. A range
wider than its quote can slide a long way and still hold the quote. Crossing a heading is what
shows it. To cite two sections, write two links.

Line numbers move. When the gate goes red, the finding names the range the passage moved to —
copy it. That range is only as wide as the quote, so widen it back out if your citation covered
more.

`UPDATE_GOLDENS=1` does the copying where nothing needs widening. The quote must be in one
place, and the citation exactly as wide as it. Then the digits are rewritten in the link and in
the label. The gate goes on naming the rest.
