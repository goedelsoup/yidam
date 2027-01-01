# Anatomy of a tag

Would you publish all three sentences in this station review?

```yaml
description: |
  The review concerns Canyon Outlet. [verified]

  Flag the earlier rows for review. [inference]

  The identity of the other station remains unknown. [open]
```

The request names Canyon Outlet. A reviewer recommends caution because two records disagree. Neither record identifies the other station.

An **evidence tag** records how the author supports an assertion. That judgment is its **evidence standing**.
All three sentences belong in one node. Which ones you quote changes [who can receive the memo](#the-audience-for-a-claim).

This example comes from the fictional [citation lab](../scripts/citation-lab.py).
[Choose a tag](#a-decision-for-each-assertion), [check what counts](#what-counts-as-a-claim) or [read the claims through the CLI](#the-claims-a-reader-receives).

To record provenance, start with the distinction you need.

| Reader’s question | Where to look |
|---|---|
| What supports this assertion? | [Source links](#the-evidence-behind-a-tag) |
| Which issue or record should I look up? | [References](#references-and-evidence) |
| What did another node say? | [Local](#local-citation) or [foreign](#foreign-citation) citations |
| How well supported is this relationship? | [Edge tags](#an-edge-as-a-claim) |

## The three evidence standings

Read the standings in descending order of support, from `verified` through `inference` to `open`.
There are no numerical distances between them. Two independent inferences can agree while the underlying fact still needs a witness.

### Verified

**Which words in the primary record establish this?** Link the node to a committed primary source through the catalog.
Keep the wording close enough that a reviewer can point to the evidence for every part.

The request establishes “The review concerns Canyon Outlet.” It gives no instruction to exclude rows.
Writing “The requester ordered us to exclude earlier rows. [verified]” would attribute the reviewer's decision to the requester.

Suppose the publisher withdraws the attribution. You can still verify what the first register said by reading that edition.

Confidence alone cannot establish provenance. If only a republisher carries the figures, name the substitute and use at most `[inference]` for the underlying measurements.
You can still verify what the republisher printed against a committed copy.

### Inference

**What step did the author supply?** Start with verified observations. State the reasoning that connects them to the conclusion.

The installation log dates the station after the regulation change. The register includes earlier readings.
Flagging those rows is a reasonable precaution. The reviewer could explain the recommendation even if another reviewer chose to exclude them immediately.

“The earlier rows came from Station B. [inference]” goes too far if neither record mentions B.
Ask what evidence selects B from every other station. Without that connection, leave the identity open.

### Open

**What would settle the question?** Name the missing observation or the disagreement. An unresolved claim can be worth keeping indefinitely.

“Which station supplied the earlier rows? [open]” gives the next researcher something to look for in the archive.
A signed transfer sheet identifying the station could settle it. A matching date alone might support an inference.

Avoid marking everything open because one detail is missing.
If the correction establishes that the rows belong elsewhere, record that finding separately from the unknown station name.

## The anatomy of the marker

![The standing and qualifier sit inside the brackets. The station register link follows them.](../yidam/web/docs/public/diagrams/tag-marker.png)

[Enlarge the annotated marker](../yidam/web/docs/public/diagrams/tag-marker.svg)

A plain marker is the safest spelling. Put it beside the sentence it grades. Keep the source link outside the brackets.

A **qualifier** narrows what you assert. Removing “for the first edition” could turn a historical reading into a claim about the current register.
Preserve that limit when quoting the sentence.

```yaml
description: |
  The register assigns both periods to Canyon Outlet. [verified — for the first edition]
  See the [station register](../../catalog/log.md).
```

### Spellings

| Text in prose | Reading |
|---|---|
| `[verified]` | One verified assertion |
| `[verified — for the snapshot]` | One verified assertion limited to that snapshot |
| `[verified as proposed]` | One verified assertion about the proposal |
| `[inference: only for earlier rows]` | One inference with a qualifier |
| `[open — unanswerable: superseded]` | One open assertion with a recognized reason |
| `[verified — Pearl 2009]` | Citation inside the marker. [Separate attribution from standing](#references-and-evidence) |
| `[verified for the ratio; inference for the conclusion]` | Two standings. Write two assertions |
| `[Verified]`, `[ open ]`, `open` | None matches a plain inline marker |

Use lowercase for the standing. Plain prose markers match literally, including the brackets.
A declared claim field also accepts a bare value like `verified`. Quote bracketed YAML values so YAML reads them as strings.
See [claim fields](#statement-and-node) for single values and sequences.

The [tag parser](../yidam/cli/src/claims/tags.rs#narrowing_detail) recognizes a narrowing detail beginning with **as**, **for**, **which**, **only**, **not** or **insofar**.
It matches the first word without regard to case. “Fordham” cannot stand in for “for”.
A second lowercase standing word in the detail disqualifies an ordinary qualifier.

Whitespace can introduce the qualifier. The separator characters are `—`, `–`, `-`, `:`, `;`, `,`, `|`, `/` and `=`.
Prefer the spaced em dash for readability.
The scanner can follow nested brackets and wrapped details within one block. It collapses whitespace when reading the detail.
Use the full `[open — unanswerable: …]` form for a [reason to stop searching](#the-different-meanings-of-open).

## The scope of a tag

**Scope** tells a reader which assertion carries the standing. A qualifier tells the reader how far that assertion goes.
A verified station can have an uncertain start date and an inferred connection to another station.

![A station, an assertion about dates, a replacement relationship and a foreign attribution carry independent judgments.](../yidam/web/docs/public/diagrams/tag-scope.png)

[Enlarge the four locations](../yidam/web/docs/public/diagrams/tag-scope.svg)

### Statement and node

Suppose a station class records whether the station itself is attested.
Declare the property in `.yidam/corpus/gage.ont.yml`. These excerpts extend the lab for illustration.

```yaml
properties:
  - name: attestation
    type: claim
    description: Evidence for the existence of this station.
```

In the station instance, keep uncertainty about dates in the description.

```yaml
description: |
  When did recording begin? [open]
properties:
  attestation: verified
links:
  - target: ../../catalog/log.md
    relationship: sourced-from
```

The question has scope `statement`. The property has scope `node`. Neither overrides the other.
A tagged sentence inside an ordinary text property also has statement scope.

The class declaration gives the field its meaning. Naming a string property `claim_tag` alone gives a bare `verified` no special force.
For a single judgment, prefer `attestation: verified` or `attestation: "[verified]"`. Each returns one node claim.

A claim field can also hold several values. This example illustrates how yidam compares them. Use separate named properties when the judgments concern different facts.

```yaml
properties:
  attestation:
    - verified
    - open
```

This returns two node claims. For [edge comparisons](#an-edge-as-a-claim), yidam takes the weakest standing across all node claims, here `open`.
The reader recognizes declared fields directly under `properties:` or at the document root. A matching key buried in an arbitrary mapping has no node standing.

The compact YAML sequence `attestation: [verified, open]` gives the same two node claims.
Sequence brackets belong to YAML. They contribute no extra prose marker and trigger no malformed-tag warning.
Both `attestation: [verified]` and `attestation: "[verified]"` yield one node claim. The first holds a one-item list, the second a string.

### One entry in a list

A class can give each entry its own evidence standing. For example, declare an observation list with a typed field.

```yaml
properties:
  - name: observations
    type: list
    fields:
      - { name: period, type: string }
      - { name: claim_tag, type: claim }
      - { name: source, type: ref }
```

The instance can distinguish the two periods.

```yaml
properties:
  observations:
    - { period: earlier, claim_tag: open }
    - { period: later, claim_tag: inference, source: log }
```

The reader sees two statements with property `observations`. Their text identifies `observations item 1` and `observations item 2`.
Only a top-level claim property declares the node's standing. An open entry therefore leaves the station's attestation alone.

Here `source: log` names the catalog entry for the later period.
A list whose record declares a claim field gets an [extra source check](../yidam/cli/src/cmd/lint/edge_claims.rs#entry_source_unresolved).
It resolves nonblank `source` values by the same rules as an edge, even on an inference. An ordinary [ref property](#reference-strings-and-typed-properties) carries no such resolution requirement.

### Local citation

A second node in the original briefing can quote the opening recommendation.
Put `cites:` beside `links:`. A citation records the words you used and creates no traversable edge.

```yaml
cites:
  - node: gage/canyon-outlet
    tag: inference
    span: Flag the earlier rows for review.
```

Omitting `package` selects the current corpus. Yidam reads the same tree and ignores `commit`.
It normalizes whitespace when matching the span. Case, punctuation and wording still matter.

The citation's `tag` must match the [weakest standing overlapping the span](../yidam/cli/src/citation/local.rs#governing).
Both `verified` and `open` cause `local-citation-tag-drift` here. A declared tag also fails if no tagged claim covers the quotation.
Grade your own conclusion separately.

When the corrected briefing replaces “Flag” with “Exclude”, the original span disappears.
Read the correction and reassess your conclusion before changing the quotation.

### Foreign citation

The original briefing records what the analysis repository concluded.
Replace the placeholder with the manifest commit you read. The pin comparison accepts matching commit prefixes. Omit `commit` for a path dependency.

```yaml
cites:
  - package: analysis
    node: gage/canyon-outlet
    commit: "<full commit ID>"
    tag: inference
    span: Our installation log puts the earlier rows in doubt.
```

The producer owns this `tag`. It records the standing observed at that revision.
The briefing author independently grades the recommendation to flag rows.
The [foreign citation checks](../yidam/cli/src/cmd/lint/citations.rs#findings) inspect the installed text and pin. They cannot validate the producer's judgment.
A changed pin can leave the quotation intact. A missing span requires review even if the pin matches.

## What counts as a claim

The [claim reader](../yidam/cli/src/claims.rs#is_narrated) distinguishes a writer applying a marker from a writer discussing one.
Predict the count for each row before reading the explanation.

| Prose | Claims | Reason |
|---|---:|---|
| The cause remains `[open]`. | 1 | The writer applies the marker |
| This node now carries `[open]`. | 1 | Present tense |
| The `[open]` tag marks a question. | 0 | Naming noun |
| An earlier draft said it was `[open]`. | 0 | Past report |
| This claim is not `[verified]`. | 0 | Negation |
| Two of those three `[open]`s are closed. | 0 | Plural |
| `[open questions](questions.md)` | 0 | Markdown link label |
| First date? `[open]` Last date? `[open]` | 2 | Two occurrences |

Backticks leave an assertion visible. A fenced code block displays an example and contributes no claims.
Markdown link labels such as `[open](url)` and `[verified][source]` contribute no claims.

Yidam skips YAML comments, citations, links and stored findings when scanning the node's own prose.
A hash inside a quoted string or a block scalar is still text.
The citation reader checks `cites:` separately. A quoted tag or a verbatim span with markers keeps its original wording without adding a local assertion.

A class definition can contain a well-formed marker that lint notices but claim totals omit.
Put the argument in an instance if readers need to retrieve it.

<details>
<summary>The four tests for a mention</summary>

- A plural or possessive ending follows the marker.
- The next word is `tag`, `claim`, `marker` or `token`, including their plurals.
- The preceding clause contains `carried`, `said`, `stated`, `called`, `wrote`, `written`, `tagged`, `marked` or `read`.
- The clause contains `not`, `never`, `no`, `nobody`, `nothing`, `none`, `neither` or `no longer`.

The last two tests look back at most 18 characters. A period, semicolon, colon, newline, exclamation point, question mark or comma ends that search.
A negation in the previous sentence therefore leaves a following marker active. Qualified markers undergo the same tests.
These word lists can miss a paraphrase. Inspect the extracted text if the count surprises you.

</details>

The [statement reader](../yidam/cli/src/claims/statement.rs#statement_around) finds the sentence around a marker.
It joins wrapped prose and recognizes boundaries such as blank lines, new list items and sibling YAML keys.
A decimal point inside a measurement need not end a sentence.
Use one assertion per sentence and separate paragraphs where readers could attach a marker to the wrong words.

## The evidence behind a tag

Follow a verified statement back through its node, the catalog entry and the primary record.
In the lab, the station's `sourced-from` link resolves to `.yidam/catalog/log.md`. Read the request there before accepting the first sentence.

One source can support several sentences. The sourcing check works at node level.
A single recognized source can satisfy that check even when the last sentence exceeds the evidence.

The [catalog lookup](../yidam/cli/src/cmd/lint/checks/catalog.rs#linked_paths_from) follows `links:` targets and Markdown links in prose.
It also reads `source` on edges and evidenced list entries, plus `of` on declared quotations.
See [how to check a quotation](walkthroughs/obligations-register.md#quoting-the-contract) for the distinction between checking words and grading a claim.

Suppose the register lists the earlier rows under Canyon Outlet. The reviewer writes this.

```text
The register lists the earlier rows under Canyon Outlet, so the periods are comparable. [verified]
```

Separate the observation from the conclusion and expose the missing premise.

```text
The first register lists both periods under Canyon Outlet. [verified]
The common name suggests a continuous series. [inference]
Did the station move between periods? [open]
```

A committed decision record can establish what the corpus decided.
Link to its file in prose or through `links:`. For an edge or list entry, name the decision by ID or file stem in `source:`.
A decision to pool readings establishes the policy. It cannot establish that the station stayed put.

A direct transcription of a primary source can carry implicit verification under the [authoring guidance](../yidam/prelude/guidelines/agent-conduct.md#mark-claim-confidence).
Readers that extract tagged claims still omit untagged sentences. Mark non-obvious assertions explicitly, especially when combining transcription with interpretation.

## References and evidence

A tag records your judgment. A **reference** names something a reader can look up.
A source link lets the reader check the judgment against a record. The same node can need all three.

### A reference inside a tag

Suppose issue 362 tracks a review of the Canyon Outlet installation log.
An older node puts the issue number inside the marker.

```yaml
description: |
  The station opened after the change. [verified — #362]
```

The issue number tells us where to follow the discussion. It places no limit on the assertion.
Yidam counts zero claims here and warns with `claim-tag-malformed`.

Move the issue into the node's top-level `references:` list. Keep the standing beside the sentence.

```yaml
description: |
  The station opened after the change. [verified]
references:
  - issue/362
```

Now yidam counts one verified statement. If this is all the node says about its sources, `verified-unsourced` warns.
Even adding `catalog/log` to the list leaves that warning in place.

Read the installation log. If it establishes the opening date relative to the change, link the node to the committed entry.
Here is the complete example, assuming the log lives at `.yidam/catalog/log.md`.

```yaml
class: gage
label: Canyon Outlet
description: |
  The station opened after the change. [verified]
references:
  - issue/362
  - catalog/log
links:
  - target: ../../catalog/log.md
    relationship: sourced-from
```

The link clears the sourcing warning. The reference list names resources for the whole node.
Its order cannot pair an issue with a particular sentence. For another corpus's assertion at a pinned revision, use a [foreign citation](#foreign-citation).

### Reference strings and typed properties

Each `references:` entry is a string in the [RFC-0032 reference grammar](rfcs/0032-reference-grammar.md).
The [reference check](../yidam/cli/src/cmd/lint/checks/instances.rs#reference_not_in_the_grammar) checks segment counts, slug spelling and permitted fragments.
Free text such as `issue 362` triggers `reference-not-in-the-grammar`. A valid spelling alone cannot tell you whether the issue exists.

`reference-unresolved` warns on a `node` entry when this corpus has no such node. It does not check
an entry of another kind, one that names another corpus, or one pinned with `@<revision>`.

Use `type: ref` when a class gives a reference a specific role. For example, declare a field for the issue that tracks the review.

```yaml
# gage.ont.yml
properties:
  - name: review_issue
    type: ref
    description: Issue tracking the review.
```

```yaml
# gage/canyon-outlet.yml
properties:
  review_issue: issue/362
```

The [property check](../yidam/cli/src/corpus/value.rs#property_type_violation) requires a nonempty string.
A YAML number such as `362` triggers `property-type`. The string `issue 362` passes this type check even though it fails the reference grammar.
This field neither populates `references:` nor declares a standing. A [typed claim property](#statement-and-node) serves the latter purpose.

### Migration of existing tags

On the current CLI, edit the node by hand. Move `#362` to `references:` as `issue/362` and reduce the marker to `[verified]`.
The second example shows the result. Add the source link in the third example after checking the evidence.
Keep any qualifier that limits the claim. Leave quoted citation spans and YAML comments intact.

For an older corpus, `cli/v0.38.0` was the last release with the [reference migration](cli-reference.md#migrations-a-release-has-dropped).
Run `yidam doctor` to check for retired migrations. With that older release installed, preview the changes from the corpus root.

```sh
yidam migrate --dry-run references
```

For the original example, the preview reports one reference and one tag to collapse.
That release can also rewrite markers inside quoted spans and YAML comments. Inspect each listed node for those markers before applying the migration. If you find any, use manual edits instead.

```sh
yidam migrate references
git status --short
git diff -- .yidam/corpus
yidam lint --format json
```

Inspect the new record under `.yidam/migrations/` and check the remaining warnings before committing.
For `[verified as proposed in #362]`, the old command records `issue/362` and keeps the entire qualifier.
Running the preview again finds no further work on the collapsed marker.

## An edge as a claim

A roster prints a clerk's address and names the workplace. A researcher infers residence from the address.
These excerpts assume the class licenses both relationships and the catalog contains `1889-municipal-register`.

```yaml
links:
  - target: ../place/ward-nine.yml
    relationship: resided-in
    claim_tag: inference
  - target: ../place/city-hall.yml
    relationship: worked-at
    claim_tag: verified
    source: 1889-municipal-register
```

The second edge needs its own source, even if the clerk's description already cites the register.
Name a catalog entry by file stem or relative path, or a decision record by ID or file stem.
If the address could be a mailbox, consider a narrower relationship such as `received-mail-at` where the ontology allows it.
Omit the edge if you cannot defend even that claim.

Two verified endpoints can support an inferred connection. Conversely, a verified edge can overstate what its endpoints declare.
Yidam compares the strongest standing on the link with the weakest declared endpoint standing.
It skips question nodes and endpoints without a declared standing. Open sentences in a station description cannot lower that comparison.

Each recognized value in a link's `claim_tag` list yields an edge claim.
With required empirical tags, the [edge linter](../yidam/cli/src/cmd/lint/edge_claims.rs#standing_of) reports a misspelling even when another list item is valid.
In `claim_tag: [verified, typo]`, the verified item still needs a source and sufficient endpoint support.

Edge counts stay separate from node prose. An open edge appears as its own question with a relationship and target.

To require tags on empirical links, add this policy to `.yidam/corpus/universal.yml`.

```yaml
edge_claims:
  required: true
  structural:
    - instance-of
```

This exempts `instance-of` from the missing-tag warning. If you supply a standing or source anyway, the other edge checks still apply.

## The different meanings of open

| Form | What remains open |
|---|---|
| `Which station supplied these rows? [open]` | One assertion inside a node |
| `label: "? Which station supplied these rows?"` | The node itself represents a question |
| `[open — unanswerable: superseded]` | The uncertainty remains recorded, with a reason to stop pursuing it |

Quote a YAML label that begins with a question mark and a space.
The [question reader](../yidam/cli/src/claims/open.rs#open_claims) uses the label as a fallback when it finds no open claims.
A label alone keeps the question active. If the body marks its only question unanswerable, the label can stay.

Both `[open]` and `[open — which of the six]` put an assertion in `claims` and its node in `open-questions`.
An ordinary qualifier narrows the question and leaves it active. Open values in declared claim fields work the same way.

The terminal form accepts three reasons.

- **`not in the public record`** applies when the record available to the public cannot identify the station.
- **`out of scope`** applies when the inquiry covers Canyon Outlet alone and tracking another station falls outside its remit.
- **`superseded`** applies when a replacement series makes the original attribution question obsolete for this inquiry.

The reason matches without regard to case. Keep additional explanation outside the bracket.
`[open — unanswerable: superseded by the new series]` still counts as open, triggers a warning and leaves work outstanding.

A recognized reason keeps the claim visible in open-question results.
The [questions clock](../yidam/cli/src/claims/open.rs#owes) tracks the authoring file while either the node or any outgoing edge has an outstanding question.
A node can have a recognized reason for every open sentence and still owe an answer about a relationship.
An unresolved question carried in `yidam.findings` also keeps the node active. These carried questions appear in discovery independently of tagged claim totals.

## The life of a tag

Imagine a separate history for the same station. Each revision records a judgment about who supplied the earlier rows.

![Matching dates support an inference. A signed record supports verification. A retraction reopens the attribution.](../yidam/web/docs/public/diagrams/tag-history.png)

[Enlarge the revision history](../yidam/web/docs/public/diagrams/tag-history.svg)

A transfer sheet could take a question directly from open to verified. A reviewer might also demote a claim without receiving new evidence.
Perhaps the signature certified receipt of the file, while the author had assumed it certified the measurements.

Record the reason in the commit. Revise the tag when the support changes.
Correct the sentence when the record establishes a different fact. Withdraw advice that depended on a premise you can no longer defend.
Git preserves the previous reading and its sources for later review.

The [correction lab](new-evidence.md) shows how to locate affected nodes.
Yidam can detect a changed source or missing quotation. A reviewer still decides which conclusions survive.

## The claims a reader receives

Run the [three-repository lab](trace-a-claim.md) from the template root with Git, Python 3 and the [CLI](installation.md).
The lab creates disposable repositories. Its Git tags `flagged` and `excluded` name snapshots of the entire review.

```sh
python3 scripts/citation-lab.py --chain
```

Change into the printed `briefing` directory. Compare the opening example with the corrected node on `main`.

```sh
git diff flagged excluded -- .yidam/corpus/gage/canyon-outlet.yml
yidam claims --node gage/canyon-outlet --format json
yidam claims --node gage/canyon-outlet --standing inference --format json
```

The recommendation changes from flagging rows to excluding them. Both recommendations are judgments.
The unfiltered result contains three local claims. The filtered result contains one.

Here is the single object inside `claims` from the filtered run on yidam 0.38.0.

```json
{
  "class": "gage",
  "decisions": [],
  "node": "gage/canyon-outlet",
  "property": null,
  "qualifier": null,
  "relationship": null,
  "scope": "statement",
  "sources": [".yidam/catalog/log.md"],
  "standing": "inference",
  "target": null,
  "text": "Exclude the earlier rows from the Canyon Outlet comparison."
}
```

The [MCP server](mcp-server.md) returns the same claim for the `claims` tool with these arguments.

```json
{"node": "gage/canyon-outlet", "standing": "inference"}
```

Read `text` together with `standing` and `qualifier`. A bare marker gives a null qualifier.
For `[verified — for the snapshot]`, the qualifier is `for the snapshot`.
A node judgment returns the node label and names its property. An edge supplies `relationship` and `target`.
Every claim from the node shares its `sources` and `decisions` lists. In the observation example, both items show the log even though only the second names it.
Read the original entry to identify its own source.

Compare `returned` with `total` before assuming you have every match. The [claims tool](../yidam/cli/src/cmd/serve/claims.rs#claims) lists local assertions only.
The default limit is 50. Change it with `--k` on the CLI or `k` in MCP.
Call `claim_tags` for the basic vocabulary and spellings. Use `get_node` to read the surrounding argument.

For a corpus overview, `yidam status` counts tagged claims. Use `yidam open-questions --format json` to inspect the outstanding subjects and recorded reasons.
The [editor](editor-setup.md) highlights claims and displays diagnostics. Check the extracted results when reviewing a highlighted passage.

## What lint can establish

Run `yidam lint --format json` and inspect the findings for the node and its class.
These are the default severities. An informational finding or warning can still reveal a material error in an argument.

| Finding | Severity | Repair |
|---|---|---|
| `claim-tag-malformed` | Warning | Move a citation outside, split two standings or repair an unanswerable reason |
| `reference-not-in-the-grammar` | Warning | Check the kind, path and fragment in each [reference string](#reference-strings-and-typed-properties) |
| `reference-unresolved` | Warning | Write the node's present id, or remove the entry |
| `verified-unsourced` | Warning | Link the node to supporting catalog evidence or a relevant decision, or reconsider its standing |
| `class-claim-uncounted` | Info | Move assertions that need counting from the class definition to an instance |
| `claim-property-undeclared` | Info | Check where the value occurs. Declare a claim field for a genuine property. Leave a citation's `tag` in `cites:` |
| `entry-source-unresolved` | Error | Correct the source on the individual list entry |
| `property-type` | Error | Use a valid standing for `claim` and nonempty text for `ref` |
| `edge-untagged` | Warning | Supply a valid standing on a required empirical link |
| `edge-verified-unsourced` | Warning | Name the verified link's source or revise the assertion |
| `edge-standing-unheld` | Warning | Compare the relationship with both endpoints. Reassess whichever claim overstates its support |
| `edge-source-unresolved` | Error | Repair the nonempty source name or path, even on an inferred link |
| `source-decision-superseded` | Warning | Read the later decision record. Name it instead if it replaces the part the claim rests on |

The malformed-marker check reads instance and class files. It masks inline code, while the claim counter can count markers inside backticks.
A misspelling can also pass silently as ordinary text.
A citation's `tag` belongs to the citation. It requires no class property declaration. See [citation findings](#citation-findings).

The [edge checks](../yidam/cli/src/cmd/lint/edge_claims.rs#checks) apply the missing-tag policy separately from source resolution and standing comparisons.

### Citation findings

| Finding | Severity | What to check |
|---|---|---|
| `local-citation-unresolved`, `external-citation-unresolved` | Error | Does the cited node exist in the selected corpus? |
| `local-citation-span-drift`, `external-citation-span-drift` | Error | Is the span present and still verbatim? |
| `local-citation-tag-drift` | Error | Does the declared tag match the local span's standing? |
| `local-citation-untagged` | Info | A local node quotes a span without recording its standing |
| `external-citation-pin-moved` | Warning | Compare the recorded revision with the installed one |
| `external-citation-unpinned` | Info | The dependency uses a path or lacks a manifest commit |

A `cites:` entry alone cannot satisfy the local verified-source check.
Even a clean lint report leaves a question for the reviewer. Does the linked record establish every assertion attributed to it?

## The audience for a claim

A downstream memo can quote only the request, add the recommendation or include the unresolved identity.
In the lab, [derive check](cli-reference.md#derive) computes the weakest standing among the local spans it can locate.
Keep each span within one prose paragraph. The memo can omit `tag` because the checker computes it. A supplied tag must agree.

A located span without a governing claim contributes `open`. A memo citing nothing also gets `open`.
If the memo supplies citations but none can be located, the tier is null. Check for errors even when the audience appears permissible.
If the cited paragraph declares a refusal under `refuses:`, quote that refusal or address it in `answers:`.

![The request alone can go public. Adding advice requires attribution. Adding uncertainty limits the memo to internal use.](../yidam/web/docs/public/diagrams/tag-reach.png)

[Enlarge the audience comparison](../yidam/web/docs/public/diagrams/tag-reach.svg)

Read the lab's saved trials from `briefing`.

```sh
cat ../request-only.json ../public-trial.json ../open-trial.json ../internal-trial.json
```

| Local evidence | Requested reach | Computed tier | Result |
|---|---|---|---|
| Request | `public` | `verified` | Pass |
| Request and advice | `public` | `inference` | `derive-beyond-reach` |
| Request, advice and question | `attributed` | `open` | `derive-beyond-reach` |
| All three | `internal` | `open` | Pass |

A missing quotation changes the calculation. In `../stale-memo.json`, the old advice has disappeared and only the verified request still matches.
The reported tier rises to `verified`, yet `derive-span-drift` fails the check. Read the findings before relying on the tier.

Follow each [foreign citation](across-repositories.md) to the revision pinned when the local author read it.
The local calculation cannot authenticate upstream evidence recursively. [Trace a claim](trace-a-claim.md) walks the same correction across all three repositories.

## A decision for each assertion

1. **Can you point to primary evidence for the entire sentence?** Use `[verified]` and link the record.
2. **Can you explain how verified observations support the conclusion?** Use `[inference]` and state the connecting argument.
3. **What is still missing or disputed?** Use `[open]` and say what would settle it.

Before committing, read the sentence without its neighbors. Check whether a qualifier belongs with it.
If the real assertion concerns a relationship, grade the link. If it concerns the whole node, check the class declaration.
Finally, read the extracted claim as a downstream author would. Could they tell what would change your judgment?
