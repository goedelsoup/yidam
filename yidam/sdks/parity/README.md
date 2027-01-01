# Parity

Cross-language fixture suite for the parity functions all three SDKs must implement
identically. Adding a new function to the parity surface without a fixture in this directory
is a build error — `mise run parity` enforces it before running any SDK tests.

## Executable Dafny examples

The template's `mise run verify` verifies `graph.dfy`, `links.dfy` and `sangha.dfy`, then
[fixtures.py](../spec/fixtures.py) translates the graph and link models to Python in a temporary
directory with the same Dafny installation. Translation skips a second proof run.
The generator uses local inputs, the generated models, their runtime and the
Python standard library. A missing or stale [dafny.json](dafny.json) fails the
task with a diff. The template's `mise run parity` runs the Rust, Python and
TypeScript tests against this one file. SDK tests and derived repositories
need no proof tools.

| Cases | Executable functions and comparison |
|---|---|
| Commit verbs | `ClassifyVerb` and `Recognized` for both sorted vocabularies and unknown verbs. Each SDK receives `<verb>: example` and must recover the verb. Dafny does not parse subjects or hashes. |
| Line markers | `ParseMarkers` and `ScanFrom` supply ordered markers and faults. Compare command, one-based line and fault. The SDKs' swallowed line and marker counts have no model fields and remain covered by TOML cases. |
| Extents and inline markers | `RegenScan` supplies command, form and offsets for complete blocks. For inline-only inputs, slice each model body and apply Dafny `Trim`. These valid examples expect no faults. The line parser misses inline blocks ([#3366](https://github.com/rigpai/yidam/issues/3366)). |
| Rewrites | `UpdateRegen` supplies the entire expected document. Updating `count` must leave `count-all` alone. |

The SDK adapters compare zero-based Unicode code point positions. Rust counts
the characters before each UTF-8 byte boundary, TypeScript counts code points
in the prefix ending at each UTF-16 offset, and Python uses its native indices.
The lotus and accented letter before the first inline block exercise all three
units. Inputs use LF and the common whitespace subset. Dafny trims space, tab,
CR and LF. The SDKs also trim other Unicode whitespace. The adapters preserve
the original text and compare returned strings exactly.

After editing the model or the inputs, run `mise run verify` to provision the
pinned tools and inspect any diff. To refresh from the repository root, run

```sh
PATH="$(mise where github:dafny-lang/dafny@4.11.0)/dafny:$PATH" python3 yidam/sdks/spec/fixtures.py --write
mise run verify
mise run parity
```

To reproduce an SDK mismatch after parity setup, add `unknown` to Python's
operational verbs for one process. The test should report `Operational` for
`unknown: example` where the model expects `Epistemic`.

```sh
cd yidam/sdks/python
.venv/bin/python -c 'import pytest; from yidam_core import git; git._OPERATIONAL_VERBS |= {"unknown"}; raise SystemExit(pytest.main(["-q", "tests/parity/test_dafny.py", "-k", "unknown"]))'
```

### Instance links and cycles

[link_examples.py](../spec/link_examples.py) supplies the node paths, raw
targets and effective acyclic declarations for the `links` section of
[dafny.json](dafny.json). A declaration gives the owner class, direction,
relationship and either `true` or a group name. Each source creates one
instance. Targets alone create nothing. Dafny computes the resolutions,
orders, components and projected edges. The generator sorts set outputs.

The CLI suite runs [check_links.py](check_links.py) against its built binary.
To use an installed binary from the repository root, run

```sh
python3 yidam/sdks/parity/check_links.py "$(command -v yidam)"
```

The `migrations` section uses `Migration.Allowed` and `Migration.Rewrite`
to predict a collision, a same-class rename and two moves to another class.
The suite runs `rename` in a temporary corpus and checks the graph before
and after, including the raw spelling and resolved path of each target.
The cases exercise a sibling, a self-link, an inbound link and an unaffected
spelling containing `./`. A collision must fail without changing any instance
bytes. One move exercises links that climb above the corpus and then re-enter it.
The inbound link and self-link follow the move. An outgoing link that still
resolves correctly keeps its spelling. Cross-class cases check reference
rewriting only.

Each input becomes a temporary corpus. `graph --format json` supplies the
resolved paths and file existence. `lint --warn --format json` supplies
`edge-cycle` findings. Each finding must consume one expected component by
anchor and participating relationships. The runner checks every member and
every hop of the printed loop against the model. A self-link is one hop.
Missing, duplicate or extra findings fail. The model allows any witness.
The CLI chooses a shortest one.

The model works on absolute component sequences with a supplied corpus root.
Both slash spellings separate target components. It folds dot segments
lexically and checks the final boundary, so a path can leave and re-enter.
An in-scope path absent from the instance set is missing. The examples put
no other files at target paths. Symlinks, drive letters and filesystem
existence outside the instance set are outside this comparison.

HTTP(S) follows the historical Dafny external rule. The CLI treats these
spellings as paths ([#3372](https://github.com/rigpai/yidam/issues/3372)).
For these inputs the runner checks that neither reaches a local instance
or creates a cycle. It does not equate their path spellings or require
agreement about the separate `dangling-edge` finding.

## Resolution settlements

[ResolutionFixtures.lean](../spec/ResolutionFixtures.lean) supplies parent,
elector and result trees. Lean computes which nodes and triples are absent
from every parent and whether a participating tip holds each introduction.
In [resolutions.json](resolutions.json), each introduction gives a subject,
either `null` or a relationship and target, and a held flag. The separate
`accepted` verdict comes from `GraphScope`. A named unresolved question can
pass without a witness. Its outgoing edges still need one.

The [Rust test](../../cli/src/cmd/lint/scope/tests/conformance.rs) commits
the trees on separate branches, records the actual tip hashes and settles
the result and record together. It compares the full list of introductions,
including held flags, and the scope verdict. An unverifiable audit fails the
test. For merges and named questions it repeats the comparison after replacing
the record and again after deleting it in a later commit.

Lean receives explicit moves for the single-parent rename examples.
`projected_links` checks the two endpoint substitutions and a collision.
Git sees only the files and must detect the moves. The examples do not
establish a similarity threshold. They supply the question mapping and
exercise structural scope only. They cannot decide tensions from prose,
compare claim standing or establish full admissibility.

Edit `cases` in the Lean source. From `yidam/sdks/spec`, regenerate with

```sh
lake build Yidam
lake env lean --run ResolutionFixtures.lean write
```

From the repository root, `mise run verify` checks freshness byte for byte.
Run `mise run test-cli git_settlements_match_lean` to replay the histories.

## Parity surface

| Function | Contract |
|---|---|
| `parse_instance` | Parse a corpus node — `.yidam/corpus/<class>/<name>.yml` — into a `CorpusInstance`, keeping every top-level key it does not name |
| `classify_commit` | Classify a commit message as `Epistemic` or `Operational` by its verb |
| `parse_markers` | Parse `REGEN` and `TEMPLATE` markers from file content, and report blocks that took lines which were not theirs |
| `update_regen` | Replace the content inside a named `REGEN` section, preserving the marker |
| `mask_findings` | Blank a document's top-level `yidam:` block — its finding records — to spaces, keeping every index and line ending, so a whole-text reader does not read a record's `detail` as the node's words |
| `update_node_regen` | `update_regen` for a node file: only closed inline blocks, read through `mask_findings` and the code mask; a value of more than one line writes nothing |
| `is_recognized_verb` | Whether a leading commit verb is in the closed vocabulary |
| `compile_class_schema` | Compile a `.ont.yml` class definition into a JSON Schema for its instances |
| `parse_reference` | Parse RFC-0032's reference grammar — `yidam://<corpus>/<kind>/<path>[@<rev>][#<property>]`, the relative forms, and the legacy spellings — into a `Reference`. Total: `null` only for input naming no thing at all |
| `render_reference` | Render a `Reference` back to a string. The only place an identifier is built |
| `reference_conforms` | Whether every segment of a `Reference` is a slug, so it needs no escaping in any rendering — and whether its fragment names something, per kind |
| `compose_embed_text` | Compose the one string a node is embedded as, out of the node and the four field lists its class declared |
| `split_passages` | Split a composed embed text into passages no longer than a character budget, each led by the node's label (RFC-0060) |
| `read_aliases` | Read a node's other names — its `aliases:` and the properties its class names in `alias_properties:` — each kept as written (RFC-0076) |
| `read_step_contract` | Read the step contract `yidam run` hands a step through a caller's lookup, refusing a missing name in the prelude kit's words |

Any change to a function's contract — input shape, output shape, or classification logic —
requires updating ALL THREE SDK implementations in the same PR.

**The table is the count.** This document used to say "the nine" in five places while the
table held ten, and `VERSIONING.md` used to say "the six". A number written beside a list is
a second copy of the list's length with nothing keeping it honest, so the numbers are gone
and the rows are what a reader counts.

**`mask_findings` and `update_node_regen` are here because a record is not prose** (#2378). A
REGEN block quoted in a finding record's `detail` was a block to all three `scan_markers`, and
`update_regen` wrote a value into the record — whose id is a hash of those words. The CLI had masked
the record since #2366 and the SDKs had nothing to mask with. `parse_markers` and `update_regen`
keep their contracts; a caller holding a node's text masks it or writes with `update_node_regen`.
A masked character becomes one space per *index unit*, which is a byte in Rust, a code point in
Python and a UTF-16 unit in TypeScript, so each SDK's indices stay its own. The fixtures therefore
keep the blanked region ASCII, and say so where text outside it is not.

**`compose_embed_text` is here because two assemblers over one corpus are two vector spaces.**
Which string a node is embedded as is a judgement — a label, the prose the class declared, the
identifiers a query is actually typed in, the names of the things it points at — and RFC-0007 was
filed about this repository and a downstream consumer each making that judgement separately,
reasonably, and incomparably. An embedder is not a parity function; the *text it embeds* is, and
it is the half that needs no model to check.

The fixture takes a node and four field lists, all four required: `prose_keys`,
`prose_properties`, `retrievable_properties` and `alias_properties`. The third is the axis beside `prose`
(#717) — a gage's `parameter: "00060"` is not prose in any sense `node-too-long` or
`missing-description` would accept, and it is exactly what a query is typed in. The set is
*prose, then the flagged properties prose did not already carry*, and the property keys are
qualified — `properties.units` — so the de-duplication is exact rather than a guess. A class that
flags nothing composes exactly its prose, so a corpus written before either flag embeds
byte-identically.

The fourth list is RFC-0076's. The names `read_aliases` returns for the node follow its label
as `(also <names>)`, joined by `; ` and each kept as written. A node declaring none composes
exactly what it did before. A class's own aliases are not in the text, for the reason the class
is not: every member would carry one constant phrase. `split_passages` leads each passage with
the label alone, so only the first passage carries the phrase.

Resolving those lists is not in the surface. Walking `<class>.ont.yml` and `universal.yml` for
them is a question about a corpus on disk, and the CLI's `ProseFields` and `Retrievable` answer
it; what all three SDKs must agree on is what the node composes to once they are answered.
`a-stem-is-cut-at-its-last-dot.toml` exists to stop the three agreeing by coincidence: the
Rust reference reached link stems through `Path::file_stem`, which splits on `\` as well as `/`
on Windows, so the rule is written out in four steps and fixtured instead.

**`split_passages` is here for the same reason one step later (RFC-0060).** The model reads 512
tokens and drops the rest, so a node composed longer than its window was embedded as its opening
alone. The index now holds one row per passage, and which passages a text splits into is the
same kind of judgement as which text it composes to: two splitters over one corpus are two
indexes. The budget is in characters, not tokens, so the function needs no tokenizer and three
languages can agree on it; lengths are Unicode scalar values, which TypeScript has to count with
`Array.from` rather than `.length`, and `a-character-outside-the-bmp-counts-once.toml` is there to
catch the difference. A cut is a space or a tab and nothing else, because each language's idea
of whitespace differs past ASCII.

**`read_aliases` reads names and does not compare them.** RFC-0076 lets a node declare its other
spellings, and an embedding text written in any language lists them. So which entries are names,
and in what order, is held here. Each name is kept exactly as written. Whether two names are one is
the CLI's question, answered by the fold its label checks use, and no SDK repeats it. A name that
is empty or `White_Space` alone is dropped. The fixtures write no `yes`, `no`, `on` or `off` alias:
PyYAML reads those as booleans, the out-of-contract scalar `parse_instance` already names.

**`read_step_contract` reads a lookup, not the environment.** A fixture's `[input.env]` table is
the lookup, so no runner touches its own process. Blank is the Unicode `White_Space` property, as
everywhere in this surface, and a CLI test holds the refusal's words to the prelude kit's.

**`references:` is a named field, not a key that survives `extra`.** A node's reference to a thing
that is not a node — an issue, a crate, a catalog entry — goes in `references:`, as a **string** in
the grammar rather than a struct: `parse_reference` is the reader, and a struct would be a second
encoding of the identifier the grammar already spells. `parse_instance/references-are-read-as-written.toml`
also pins that an unreadable entry is **kept**: a lint check is what names it, and a parser that
dropped it would hide it from the check.

It had to be named. The key already reached `extra`'s passthrough, so a corpus could write it today
and nothing would read it — which is how `[unentered]` happened one layer up, and the exit there was
structure beside the tag rather than a mark the tooling guessed at.

**`refuses:` is named for the same reason (RFC-0045).** A node declares the refusals its prose
makes, each as `{span, inference}`, and `yidam derive check` reads them to decide what an artifact
citing that node must answer. `parse_instance/refusals-are-declared-on-the-node.toml` pins the
shape, including an entry with no `inference`. It is a field and not a fourth tag, because a
refusal is not a standing: the sentence in that fixture is `[open]` and is also a refusal.

**`not_refusals:` is named beside it (RFC-0057).** A node declares each paragraph a person
ruled is not a refusal, as `{span}`. `lint`'s `refusal-undeclared` and `derive check`'s
proposer skip a paragraph holding one, so the same false flag is not raised on every run.
`parse_instance/a-ruled-non-refusal-is-declared-on-the-node.toml` pins the shape. It is its own
list, not a flag on a `refuses:` entry, because an entry there is one an artifact must answer.

**`withholds:` is named for a check's reason (#2052).** A node declares a relationship its class
authors and it leaves unwritten on purpose, as `{relationship, span}`, the span quoting the
node's own reason. `lint`'s `only-instance-of` stops naming a relationship withheld that way.
`parse_instance/a-withheld-edge-is-declared-on-the-node.toml` pins the shape.

**Two kinds arrived by measurement, not by design (#783).** Across the five corpora that write
evidence-tag details, 496 references sit inside brackets where nothing can read them, and the two
largest shapes had no form in the grammar:

| Shape | Count | What it needed |
|---|---|---|
| `[verified — #362]` | 252 | a sixth `kind`, `issue` |
| `` [verified — `dispersion::ohio_panel::equalization_by_year`] `` | 32 | a fragment that can name a code item |

So `kind` is six, and `fragment_conforms` takes the kind: for a `crate` the fragment names a code
item or a file — `::`, `/`, uppercase and `.` all admitted, because a foreign toolchain names those
— and for everything else it stays §4.4's dotted property path.
`reference_conforms/a-code-fragment-on-a-node-does-not-conform.toml` is what fails if the widening
leaks past `crate`. §4.4's refusal is untouched: what it refuses is a fragment naming a **claim**,
which RFC-0008 measured to have no identity by surface form, and a Rust item has one a compiler
enforces.

**The reference grammar is one parser, and the round trip is why.** `parse_reference` and
`render_reference` are inverses, and `render_reference`'s fixtures are graded twice — once against
their expected text, and once by parsing that text back. The case that makes it a contract rather
than a nicety is a corpus with a class named after a kind: `skill/foo` read as a relative reference
is the *skill* `foo`, because the grammar puts a kind in that position, so a **node** in a class
called `skill` has to render `node/skill/foo`. Drop that rule in one language and only that
language's round trip fails, on only the corpora that name a class after a kind. See
`render_reference/a-class-shadowing-a-kind-names-node.toml`.

Everywhere else the shape is unambiguous without a rule, because a path's segment count decides:
`node/concept/foo` leaves a two-segment node path so `node` is the kind, and `node/foo` would leave
one so `node` is a class name.

**`reference_conforms` is reported, never required, and two of its fixtures exist to stop three
languages agreeing by coincidence.** The predicate is an explicit ASCII range in all three, not a
regex and not a library call, because `\w` matches `_` in both JavaScript and Python and
`str.islower()` is true of `é` in Python as `char::is_lowercase` is in Rust. A rule written the
convenient way in each language would pass every all-ASCII fixture and diverge on the first corpus
that was not. `an-underscore-does-not-conform.toml` and `non-ascii-lowercase-does-not-conform.toml`
are what fail when one of them is written the convenient way.

The reason conformance is reported rather than enforced here is measured: fourteen of the sixteen
corpora with tracked nodes conform, and two do not — `yidam lint --bless` is the supported way to
be one of the two (#777). A parser that refused non-conforming input would leave six of one
corpus's ten nodes unnameable and grow a fallback path in every consumer, which is the
per-surface improvisation the grammar exists to end.

**A YAML date is a string, and the three libraries do not agree about that.** The node
parser is the only parity function that reads arbitrary YAML, and scalar resolution is where
three languages quietly diverge. Given `occurred: 1886-07-04`, `serde_yaml` and the `yaml`
package both answer the string `"1886-07-04"`; PyYAML implements YAML 1.1 and answers
`datetime.date`, which `json.dumps` then refuses outright. 41% of the nodes in the measured
population carry a date, so this is not a corner. The contract is the string, the Python SDK
strips its timestamp resolver to get there, and `parse_instance/unquoted-dates-stay-text.toml`
is what fails when it is put back.

**Non-string scalar resolution inside `properties` and `extra` is out of contract**, and the
fixtures avoid it, for the same reason span fields are excluded. Given `010`, `serde_yaml`
answers the string `"010"`, the `yaml` package answers `10`, and PyYAML answers `8`; `no` is a
string to the first two and `false` to the third. That is YAML 1.1 against YAML 1.2 plus one
library's own reading, and no fixture makes three implementations of two specifications agree.
The ontology is what types these values — `<class>.ont.yml` declares them — and every consumer
reads them as text. What *is* in contract is every string value, the key sets of `properties`
and `extra`, and the difference between an absent key and a present empty one.

**`serde_yaml` above is a name, not a crate.** The Rust SDK reads YAML through its own
`yaml` module. The crate under it was `serde_yaml_ng` until #991 and is `serde-saphyr` now, a
YAML 1.2 parser in safe Rust. The options in `yidam/sdks/rust/src/yaml/backend.rs` keep the
answers above: `010` and `no` stay strings. The switch was a new scanner and so a new contract.
Every fixture reads as it did. What moved is out of contract: a
custom tag is dropped, and an integer past 64 bits is a float.

**Sorted means code-point order.** Rust sorts a `String` by UTF-8 bytes and Python by code
point, and those two agree everywhere. JavaScript's default comparator orders by UTF-16 code
unit, which puts an astral character *below* every BMP character from U+E000 up. No function on
the surface returns a sorted list today. One that does needs an explicit comparator in TypeScript,
and a fixture pairing an astral character with a BMP one above U+E000, because every ASCII
fixture passes either way.

**Floats are compared exactly unless a domain declares otherwise.** No fixture in this
suite carries a float. The domain suite does, and its rule — bit-identical by default, a
tolerance only when declared with its unit and its reason — is in
[`domains/parity/README.md`](https://github.com/rigpai/yidam/blob/main/yidam/domains/parity/README.md#comparing-floats).

**`classify_commit` reads its first line by the rule `parse_markers` does (#1666).** The first
line ends at the first `\n`, with one `\r` directly before it dropped, and the line, the verb
and the subject are each trimmed by Unicode `White_Space`, as Rust's `str::lines` and
`str::trim` do. A U+2028, a form feed or a lone `\r` is part of the subject; a leading U+0085
is trimmed, so the commit is classified by the verb after it; a U+FEFF or U+001C–U+001F stays
on the verb, so the commit is not Operational. Python's `splitlines` cut the subject at the first
of these and lost the whole line when one led it, and `strip` and JavaScript's `trim` each moved
a commit between kinds. Both SDKs now share the line rule and the `White_Space` set with their
marker modules rather than calling the built-ins. The fixtures with `(#1666)` in their
description are what fail when either is put back.

**`compose_embed_text` and `parse_reference` trim by Unicode `White_Space` (#1699).** A value is
empty, and a reference is refused, when it trims to nothing; the end of each value and both ends
of a reference are cut by `str::trim`'s set. A U+0085 is trimmed, so a value of only that is
empty; a U+FEFF or U+001C–U+001F stays, so a value of only one is text and a reference holding
one at either end keeps it. Python's `strip` and JavaScript's `trim` each moved the answer for
one of these. Both SDKs now pass the shared `White_Space` set to every trim in the embed, prose
and reference modules. The fixtures with `(#1699)` in their description are what fail when a
built-in is put back.

## Fixture format

Each fixture is a TOML file under `fixtures/<function>/`:

```toml
function = "<function name>"
description = "<what this case exercises>"

[input]
# function-specific input fields

[expected]
# expected output (or [[expected]] for array outputs)
```

Span fields (`span`, byte offsets) are intentionally excluded from fixtures. Byte boundary
behavior varies across parsers and is not part of the cross-language contract; text and
tag values are.

### `parse_markers` and malformed blocks

`parse_markers` has a second output, reached through `scan_markers` (`scanMarkers` in
TypeScript): the blocks whose extent the scan could not read the way they were meant. The
marker sequence itself is unchanged and stays the contract it was; this is the diagnostic
beside it (#524).

A fixture declares them as an array beside `[[expected]]`:

```toml
[[expected_malformed]]
command = "yidam status"
line = 3                       # 1-indexed, the open tag's line
fault = "ClosedOnAnothersTag"  # or CloseTagMissing, OpenArrowMissing
swallowed_lines = 6            # lines after the open tag this block took as its own
swallowed_markers = 1          # how many of those open a marker — markers now lost
```

**Absent means none, not "not checked".** All three runners read the field as an empty list
when it is missing and assert the scan reported nothing, so every fixture written before it
existed is now asserting its input is well-formed. A field that were merely optional would
leave four fixtures silently ungraded on the half that was just added.

`line` is why this is a contract and not three separate diagnostics. TypeScript reached it
with `split('\n')`, which leaves a trailing empty element on any text ending in a newline —
invisible while the only output was markers, and one extra swallowed line the moment one is
counted. `close-tag-missing.toml` is what fails when that is reintroduced.

**A line ends at `\n` and nowhere else, and whitespace is Unicode `White_Space` (#1620).** One
`\r` directly before the `\n` is dropped; a lone `\r`, a form feed, a vertical tab, U+0085,
U+2028 and U+2029 are all part of the line they sit in. Trimming uses the same set as Rust's
`str::trim`, so U+0085 is whitespace and U+FEFF and U+001C–U+001F are not. Python's
`splitlines` and `strip` and JavaScript's `trim` each draw these lines differently, which is
why both SDKs carry the set as an explicit list rather than calling them. A TEMPLATE line that
does not end in its arrow is not a marker and is still scanned for an inline block. The fixtures
with `(#1620)` in their description are what fail when any of this is put back.

### `compile_class_schema` and a class that is refused

A `compile_class_schema` fixture's input is a class file's stem (`name`) and its text
(`content`); each runner reads it through `parse_class` first. Since 0.25.0 that read is part
of the contract (#1636). The stem names the class, whatever a `class:` field inside the
document says. A document that does not parse, or whose top level is not a mapping, is
refused, and its fixture says so instead of naming a schema:

```toml
[expected]
refused = true
```

Each runner then asserts `parse_class` failed — an `Err` in Rust, a `ClassParseError` raised in
Python and thrown in TypeScript — and compiles nothing. An empty document is not refused: it
declares nothing, and compiles to the open schema.

### `compile_class_schema` and what a fixture cannot see

A fixture sees only the compiled schema, so a key `parse_class` reads reaches the contract only
if the schema publishes it. Since 0.26.0 two do. A class's `metrics:` (RFC-0071) is published
as `x-yidam-metrics`, one `{name, aggregate, over, by}` per metric, and an edge's
`cardinality:` (RFC-0072) rides on its `x-yidam-edges` entry. Both are annotations, like
`x-yidam-unit`: no instance is held to either. A key a metric or edge does not declare is
omitted, never written empty, and `x-yidam-metrics` is omitted when the class keeps no
metric. That is what lets every fixture written before 0.26.0 pass unchanged. Since 0.30.0 an
edge's `acyclic: true` (RFC-0089) rides there too, as `acyclic: true`. `false`, absence and a
value that is not a boolean publish no key. Since 0.32.0 an edge may name an acyclic group
instead (#2382). The name rides as the value, `acyclic: "prerequisite"`. A name is a slug other
than `true`, `false` and the YAML 1.1 boolean words `y`, `n`, `yes`, `no`, `on` and `off`. Any
other string publishes no key.

The reader keeps a metric when it is a mapping whose `name` is a non-empty string, read as
written and untrimmed. It does not judge the aggregate, the `over` or a repeated name; `lint`
does. Seven fixtures pin the read:

| Fixture | What it holds the three to |
|---|---|
| `a-metric-is-published-beside-the-edges.toml` | a sum `over` one property `by` another, and a count over nothing |
| `a-metric-is-published-as-written.toml` | an unknown aggregate, an undeclared `over` and a repeated name, all carried through |
| `metrics-that-are-not-a-list-declare-none.toml` | a `metrics:` mapping declares no metric and leaves properties and edges alone |
| `a-malformed-metric-is-read-alone.toml` | a nameless or non-mapping entry skipped beside kept ones, and a wrongly shaped key absent |
| `an-edge-declares-its-cardinality.toml` | a cardinality on some edges, absent on one, and a list read as absent |
| `an-edge-declares-it-is-acyclic.toml` | `acyclic: true` published, and `false`, a quoted `"true"` and absence publishing nothing |
| `an-edge-names-an-acyclic-group.toml` | a group name published as written beside a `true`, and an empty string, a quoted `"false"`, an unquoted `no` and a phrase publishing nothing |

## The MUST rule

**Every parity function must have at least one fixture.** There is no grace period.

When adding a new parity function:
1. Add the function to all three SDK implementations
2. Add at least one fixture to `fixtures/<function>/` in the same PR

`compile_class_schema`'s fixtures compare **parsed JSON**, not text. Key order and
whitespace are not part of the contract — three languages will not agree on either, and a
fixture demanding they did would be pinning serializer behaviour while claiming to pin a
schema.

**And every fixture directory must have a runner that reads it.** The rule runs both ways.
A directory nobody runs looks exactly like one that is doing work — it passes every gate and
asserts nothing — so anything under `fixtures/` that is not a parity function has to be named
in `parity-check`'s exception list *and* given a section here saying who reads it. The check
enforces both halves; the section you are reading exists because the first run of it found
that `reports/`, the largest family here, was documented nowhere in this file.

`mise run parity` runs the fixture check before any SDK tests and exits non-zero on any of
the three failures. It is run by the `ci (parity)` job on every push and pull request —
which it was not until #145, so for as long as this paragraph claimed enforcement, the
enforcement was of a command nobody's CI ran.

**And the third question: does every SDK answer every function?** The two rules above are
about fixtures, and both passed for as long as two functions, since removed (#2708), existed
in the Rust SDK alone — the directories were there, and one runner read them. Two thirds of
what the first line of this file promises was missing with every gate green (#530). What asks
now is `yidam/cli/tests/gates/parity_implementations.rs`, in two tests: every SDK *defines* every
function, and every SDK's runner *loads* every fixture directory. Both sides are discovered —
the functions out of `parity-check`'s own `functions` loop, the SDKs by walking
`yidam/sdks/*/tests/` — so neither can rot into naming one SDK and forgetting the others.
It reads the runners with their comments stripped, because a check that greps a whole file is
answered by the paragraph explaining what it looks for.

## Adding a fixture

1. Create `fixtures/<function>/<descriptive-name>.toml`
2. Fill in `function`, `description`, `[input]`, and `[expected]`
3. Run `mise run parity` — the new fixture is automatically picked up by all three runners

Fixture filenames have no semantic meaning beyond identification in failure output. Use
kebab-case names that describe what the case exercises, not what it expects.

## The MCP contract

`mcp/` is not part of the parity surface either. It freezes the **tool and resource
surface** three servers are meant to share — names, capability tiers, input schemas, and
call/response cases — in the shape RFC-0005 specifies. See [mcp/README.md](mcp/README.md).

It exists because the list was previously frozen in three places at once: a Rust E2E test, a
TypeScript README, and a third implementation's source. They shared **one tool name out of
five capabilities**, and nothing compared them, because comparing them was nobody's file.

Run by `yidam/cli/tests/suite/mcp_serve.rs`, which reads `mcp/tools.json` rather than restating it.
A server that declares a capability must pass its cases; one that declares it absent has
those cases skipped, and the capability flag is checked against the served tool list so the
two cannot disagree.

## The reports fixtures

`fixtures/reports/` is not part of the parity surface either, and no SDK implements it. It
holds **RFC-0001's report goldens**: a small derived repository under `basic/repo/`, the
recipe that turns it into a git repository in `basic/stage.toml`, and the exact output of
every report in every format under `basic/expected/`.

It is the largest fixture family here and it went undocumented in this file until the
check below started asking who reads each directory — which is the finding that check exists
to produce.

Runners: `yidam/cli/tests/suite/report_goldens.rs` for the goldens themselves; six test files in
`yidam/editors/vscode/test/` which drive the extension's reader against the same corpus; and
`yidam/editors/web/test/gate.mjs`, which reads the committed `expected/lint.json` directly. So
a fixture whose output changes fails the goldens and both editors together. The first two stage
the repository through `basic/stage.toml` rather than each building its own — see
`basic/README.md` for what the corpus is deliberately built to reach, and for why there were
once seven copies of that staging.

**A lint check's rationale is not in `expected/lint.json`.** Every check there reads
`"rationale": "<RATIONALE>"`, because the text belongs to the check registry rather than to the
fixture (#1634). It is pinned once, in `reports/checks.json`, which
`every_rationale_matches_the_registry_golden` in `yidam/cli/src/cmd/lint/mod.rs` writes from the
roster under `UPDATE_GOLDENS=1`. The binary still emits the full text.

**The extension's runners need `YIDAM_BIN`, and skip silently without it.** They are the only
readers here that go through a real binary, so `npm run test:unit` in `yidam/editors/vscode`
reports a clean pass while checking nothing about a fixture change. Build the CLI and export
`YIDAM_BIN` before believing that suite about anything under `fixtures/reports/`.

## The diagnostic_severity fixtures

`fixtures/diagnostic_severity/` is not part of the parity surface above, and no SDK
implements it. It pins **RFC-0016's severity table**: how a lint finding's check severity and
its baseline membership together decide what an editor renders.

It exists because that table is the one verdict RFC-0016 licenses a client to recompute. The
rule everywhere else is that the CLI computes verdicts and a client computes affordances; this
row is the exception, and the reason is stated in both implementations — the alternative is an
editor that cannot render a diagnostic without a subprocess per keystroke.

So it lives in two languages:

| | |
|---|---|
| `severity_of(severity, in_baseline) -> u8` | `yidam/cli/src/cmd/lsp.rs` |
| `levelFor(severity, inBaseline) -> Level` | `yidam/editors/vscode/src/diagnostics.ts` |

Each was pinned by a test. Neither was pinned to the other, so the two were free to be
independently right about different tables — the same shape that put one tool name across five
capabilities in `mcp/`, and that put four copies of the open-question predicate in the CLI
before one of them was found under-reporting a consumer's corpus 26 to 2.

**The fixtures carry a level name, not a number.** Neither side's numbering is shared: LSP
counts from 1 and `vscode.DiagnosticSeverity` counts from 0, so a fixture holding either would
make one of the two transcriptions assert a translation it does not perform. The four names —
`error`, `warning`, `information`, `hint` — are what both already agree on, and each side maps
them at its own boundary.

Two of the six cases (`warn-baselined`, `info-baselined`) are states the CLI never emits: the
baseline records error severity and nothing else. They are pinned because both implementations
answer them anyway, and an input neither will see is exactly where two transcriptions drift
unobserved.

Runners: the `the_severity_table_is_the_shared_fixture` test in `yidam/cli/src/cmd/lsp.rs`, and
`the severity table is the shared fixture` in
`yidam/editors/vscode/test/diagnostics.test.ts`. Both read these files rather than restating
the table; `mise run parity` does not run them, because neither is an SDK.

## The link_completion fixtures

`fixtures/link_completion/` is not part of the parity surface either. It pins the ranking of
the completion list offered where a link is being written: which relationships a class is
offered, which nodes a target is offered, and in what order.

That list is an affordance, not a verdict, and two editors compute it:

| | |
|---|---|
| `relationshipCandidates`, `targetCandidates`, `sorted` | `yidam/editors/vscode/src/graph.ts` |
| `relationship_candidates`, `target_candidates`, `sorted` | `yidam/cli/src/cmd/lsp.rs` |

The second exists so that Neovim and Helix get the list VS Code shows (#1670). `graph.json` is a
graph report in the shape `yidam graph --format json` emits, and each `.toml` case names one
question asked of it with the labels, ranks and details both sides must answer.

Runners: the `the_completion_ranking_is_the_shared_fixture` test in `yidam/cli/src/cmd/lsp.rs`,
and `the completion ranking is the shared fixture` in `yidam/editors/vscode/test/graph.test.ts`.
`mise run parity` does not run them, because neither is an SDK.

## The embed_config fixtures

`fixtures/embed_config/` is not part of the parity surface above. It holds the **embedding
reproducibility contract**: the same sentence must embed to matching vectors across fastembed
(Rust), transformers.js (TypeScript), and sentence-transformers (Python),
so that every consumer of `embed.config.json` retrieves against the same vector space.

These fixtures are run by `mise run embed-parity`, not the default `parity` task — the
runners download model weights on first run and are gated behind `YIDAM_EMBED_PARITY=1`.
Runners: `yidam/cli/tests/gates/embed_parity.rs` (Rust reference — fill `expected.prefix` from
its output), `typescript/tests/embed_parity.test.ts`, `python/tests/parity/test_embed_config.py`.

A runtime that cannot load the exact weights in `input.model_file` declares its measured
drift in a `[known_delta.<runtime>]` section with its own tolerance, rather than silently
widening the shared one.

**These numbers now travel.** `yidam index build` writes the same probe, prefix, tolerance
and known deltas into every index's `embed.config.json`, and `yidam index verify --provider
<cmd>` checks a consumer against them. A test asserts the shipped constants and this fixture
have not come apart — a witness proven here and a different witness shipped there would leave
both proving nothing.

The reason it matters is that a fixture never leaves CI. A consumer holding an index
directory and its own embedder had no probe to check itself against, so loading fp32 weights
where the index is quantized produced plausible cosine scores that were quietly wrong.
