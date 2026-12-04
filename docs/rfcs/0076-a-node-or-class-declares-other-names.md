# RFC-0076 — A node or a class declares other names

- **Status:** Implemented
- **Surface:** `check alias-declaration-invalid`, `check alias-collides`
- **Track:** I59
- **Relates to:**
  - #1905 (a class or instance cannot declare a synonym, so keyword `retrieve` misses a node
    whenever the asker uses its other name)
  - #1911 (`lint` has no finding for two nodes that are near-copies of one another), which
    owns similarity. This RFC owns exact collision (§4).
  - RFC-0060 §2.5 (the embedding contract), which §6 changes.
  - RFC-0072 (an edge declares how many), whose shape (a new optional key, a class-side and
    an instance-side check, one shared parity bump) this follows.
- **Versioning layers touched:**
  - **SDKs and parity.** Each SDK reads `aliases:` on an instance and on a class, and
    `alias_properties:` on a class (§1, §2). That is one parity bump, shared with whichever
    of RFC-0071 and RFC-0072 lands after it. The embed text (§6) is a second parity change. It
    rides the same bump when it ships with step 1 of §9, and takes a second bump when it ships
    a release later.
  - **CLI.** `lint` gains two checks (§4). `retrieve --class` and the other MCP class
    arguments accept an alias (§5). `export-rdf` writes `skos:altLabel` and `skos:hiddenLabel`
    (§5). `yidam schema` admits both keys (§5).
  - **Embedding contract.** The text a node is embedded as gains its aliases (§6). That
    changes what a vector means, so the witness gains a key and its version moves. An index
    built before it is refused, not misread, and the refusal of an older index is new (§6).
  - **MCP contract.** `get_node` and the class listings return `aliases`; `retrieve` returns
    `matched_alias` on a hit, and `class_resolved_from` when a class argument was an alias.
    Added output fields only, a minor bump. Another branch may claim
    the same number, so it is taken at merge and not now.
  - **The bump.** Minor for the CLI and each SDK. No authored file has to change (§7).
- **Downstream reference case:**
  - The survey in #1905, at yidam `d21ceee`, over about 11,340 instance files in 19 corpora.
    35 instances fill one of four properties that already hold alternate names
    (`also_known_as` on organization 18 of 35 and on person 14 of 99, `former_names` on place
    1 of 25, `name_variants` on person 2 of 38). The other 17 corpora declare none. About 20
    more nodes carry one only in prose. **No corpus declares an alternate name for a class.**
    That is the measurement the class half of this RFC does not have: it is included because
    a corpus owner asked for it and the cost is small (§3), not because 19 corpora showed the
    need.

## Summary

A node file, and a class file, may carry `aliases:`, a list of other names for the thing the
file describes. An alias is never an identity: an edge still resolves by path, and a node
is still filed under its slug. An alias is read by the search surfaces, by two lint checks,
by the RDF export and by the editor. A class may also name existing properties
(`also_known_as`) as alias carriers with `alias_properties:`, so the four spellings corpora
already use are read without a file being rewritten.

## Problem

Three things are true today, and the first is smaller than #1905 first said.

1. **Keyword search already sees an alias written anywhere in the file.** Its haystack is the
   label, the description and the raw YAML of the node, matched by substring. What it cannot
   do is match a name written nowhere in the file, and no field fixes that by itself.
2. **Vector search does not.** A node is embedded as its label, the prose its class declares,
   the properties its class flags retrievable, and `Related: <link targets>`. An alias in a
   property the class did not flag is in no vector, so `UAW` does not reach
   `united-auto-workers` through the arm that exists to bridge vocabulary.
3. **Nothing can say that two names are one thing.** Authors have coined the field four
   times, because the allen-county-ohio person guide tells them to write `also_known_as` in
   place of a second node. No check reads it, so the field can name a different node's
   label and nobody is told. And a class has no spelling at all: `retrieve --class company`
   answers "unknown class" on a corpus whose class is `organization`, with nothing to say
   that the asker was right.

## Proposal

### 1. The declaration

```yaml
# corpus/organization/united-auto-workers.yml
class: organization
label: United Auto Workers
aliases:
  - UAW
  - name: International Union, United Automobile Workers
    kind: former
```

```yaml
# corpus/organization.ont.yml
class: organization
label: Organization
aliases:
  - company
  - org
alias_properties: [also_known_as]
```

An entry is a string or `{name, kind}`. `kind` is `former` or `abbreviation`, and absent means
an ordinary other name. A kind changes the RDF predicate and the editor's detail text. It
never changes matching, so a node is as findable by a former name as by a current one.

The same key on both sides is deliberate. A node and a class already carry `class`, `label` and
`description` at the top level, so there is one reader, one normalisation and one scan, and
the differences are the meaning, not the shape (§3).

`alias_properties:` is a list of property names on the class. Each is read as an alias source
for that class's instances. Such a property must be declared `string` or `list` of `string`.
Its entries carry no kind. A property cannot be an alias source and also be `retrievable:`,
because §6 already puts aliases in the embedding and the second flag would say it twice.
`alias-declaration-invalid` reports a property that is both (§4).

### 2. Reading it

One function, `Aliases::read`, takes a document and returns the entries from `aliases:` and,
for an instance, from the properties its class named. It never fails: an entry it cannot read
is dropped from the list and reported by `alias-declaration-invalid` (§4), so one malformed
entry costs itself and not the node. This is the shape RFC-0071 chose for `metrics:`.

Normalisation is one function, shared with #1911, which shipped it first, and it is now `fold_label` in
`yidam/cli/src/corpus/fold.rs`: lowercase, a full stop or an apostrophe removed, a
named set of prose punctuation replaced by a space, whitespace collapsed. So `U.A.W.` and
`UAW` are one name, and so are `O'Brien` and `OBrien`. Three things are kept, because each is
all that tells two labels apart: a `.` or `,` between two digits, so `1.5` is not `15`; a
sign, so `+0.02` is not `−0.02`; and a `?`, so an open question is not the node it asks about.
A hyphen is a space between two letters or digits and a sign anywhere else. Every character
the function does not name is kept, `&` among them, so `AT&T` and `ATT` are two: a character
that separates words in one name joins them in another and the rule cannot tell which. Two
names are the same when their normal forms are equal. It is used for matching, for collision,
and for nothing else; the file keeps the spelling as written.

An alias is not prose. It is not counted by `node-too-long` or satisfied by
`missing-description`, for the reason `retrievable` is a separate axis from `prose`.

### 3. What an alias means, per side

| | On an instance | On a class |
|---|---|---|
| Names | this node | the kind of node, as an author or asker might spell it |
| Inherited | not by anything | **not by its instances.** `company` does not make Ford a "company" in search |
| What it resolves | nothing. The slug is the identity | a class argument: `retrieve --class company` means `organization` |
| Collision scope | the other nodes of its class: their labels, aliases and slugs | the other classes: their names, labels and aliases, corpus-wide |
| RDF subject | the node's IRI | the `owl:Class` |

The class half exists to close the gap in Problem 3, and it also answers the disagreement the
#1905 survey could not measure: two authors in one corpus who file `company/` and
`organization/` and get an "unknown class" for the second. Its cost is small because it adds
no reader and no check: one entry in the class-argument resolution (§5), one scope in
`alias-collides` (§4), one RDF triple.

### 4. Two checks

| Check | Scope | Severity | Fires when |
|---|---|---|---|
| `alias-declaration-invalid` | instance | Warn | `aliases:` is not a list, an entry is not a string or `{name, kind}`, a `kind` is unknown, a name is empty, an alias equals the node's own label after normalisation, or two entries are equal after normalisation. An entry read from an `alias_properties:` property is held to the same rules |
| `alias-declaration-invalid` | class | Error | any of the above on the class's own `aliases:`, with the class name standing beside the label, or `alias_properties:` is not a list of names, names a property the class does not declare, names one that is not `string` or a list of strings, or names one that is also `retrievable:` |
| `alias-collides` | instance | Warn | the normal form of an alias equals the normal form of the label, an alias or the slug of another node in the same class |
| `alias-collides` | class | Error | the normal form of a class alias equals the normal form of the name, the label or an alias of another class |

The two scopes do not cross. An instance alias equal to a class's name or alias is not
reported, and neither is a class alias equal to a node's label: a class argument and a node
search are two lookups, and neither reads the other's names.

Both checks are an Error on a class and a Warn on an instance, for one reason each.

- **The declaration.** A class file is a contract, and a misspelled name in
  `alias_properties:` reads as a class that named no carrier at all. That is the typo
  RFC-0071 and RFC-0072 both made an Error for their own class keys. An instance entry is
  data, and with `alias_properties:` it is data 35 nodes already carry (§7). An Error there
  would fail a corpus for adding one line to a class file, which is the rewrite §7 says is not
  owed.
- **The collision.** Two instances of one class sharing a name is a real case, which is
  #1911's "two people with one name", so an instance collision is a Warn that a node can
  answer. A class alias that two classes both claim makes `retrieve --class` ambiguous, and
  there is no real case where that is intended, so it is an Error.

**Where the collision lint lives.** Here, and not on #1911, for the exact case only. An alias
equal to another node's label is a statement the author wrote, it is decided with no index and
no threshold, and `lint` can run it on every commit. Folded-label equality between two nodes
with no alias is #1911's, and so is anything by embedding distance. #1911 may take an alias
declared on the other node as the way two nodes say they know about each other, and that is
its decision. The shared normalisation (§2) is what makes the two lints agree about what
"the same name" means.

An alias equal to a node in a different class is not reported. `Mercury` the planet and
`Mercury` the element are two nodes, and a lint that fires on them teaches authors to delete
the alias.

### 5. Reading it from outside

- **`retrieve --class`, and every MCP argument that takes a class.** A class argument is
  resolved against class names, then against class aliases, before it reaches the keyword
  filter or the vector filter. That is one resolution in front of the existing
  unknown-class rejection, and the rejection is unchanged for a name that is neither. The
  response says `class_resolved_from: "company"` so the caller is told the name moved.
- **`retrieve` results.** A hit one of whose aliases equals the query after normalisation
  reports `matched_alias` with that entry, as written and with its kind. A hit whose label
  equals the query reports nothing new, because the label is already in the result. It
  reports; it does not re-rank (see Open questions).
- **`get_node` and the class listings** return `aliases` with their kinds.
- **`export-rdf`.** `skos:altLabel` for an alias, `skos:hiddenLabel` for a `former` one, on the
  node's IRI and on the `owl:Class`. Both renderers (Turtle and JSON-LD) write it. A string
  carries no language tag, as `rdfs:label` does not.
- **`yidam schema`.** `aliases` on the node and class shapes, and `alias_properties` on the
  class shape, so a typo is underlined rather than read as absent.
- **The editor.** Link-target completion matches an alias as well as the path, so typing
  `UAW` offers `organization/united-auto-workers.yml`, with the alias in the item's detail.
  This is the part of the gain that is not search, and it needs no change to `target:`, which
  stays a path.

### 6. The embedding

`compose_embed_text` becomes: the label, then `(also <aliases joined by "; ">)` when there
are any, then the declared prose and retrievable properties, then `Related`. Class aliases
are not embedded, because the class is not in the text and the reason is stated at
`compose_embed_text`: one identical phrase in every vector of a class pulls the class together
and distinguishes no member.

The aliases are in the first passage of a node and in no other. `split_passages` leads every
passage with the label alone and is not changed, so the `(also ...)` phrase is the start of
the body and is packed once. It is counted against the first passage's 1,200 characters. A
long node is therefore reached by an alias through its opening passage, and a later passage
ranks as it does today. Repeating the aliases in every passage would change a second parity
function and spend the budget of each passage on the same words (Open questions).

This is the one costly part. The text is composed by the SDKs as well as the CLI, and the two
assemblers must agree, so it is a parity change in every SDK. It also changes what every
vector means, and the refusal that follows has to be built.

Nothing refuses an older index today. RFC-0060 §2.5 has a reader refuse a `format_version` it
does not know, and this binary knows every earlier one: a version `"1"` index is still read
after `"2"`. So a version bump alone would leave an index built without aliases readable, and
a query for `UAW` would miss with no message. Two changes close that:

- `embed.config.json` gains `"aliases": "after-label"`, and its `format_version` becomes `"3"`.
- `space_disagreement` compares `aliases` as it compares `passages`, and a witness that has no
  such key disagrees with one that has it. An index built before this release is then a
  different space, and it is refused with the rebuild message a model mismatch already
  prints.

A binary older than this one refuses version `"3"` by name, which is the §2.5 rule as it
stands. A node with no alias embeds exactly as before, so only the rebuild is owed, not a
re-ranking.

It is the part that fixes the vector arm, which is the arm that misses without a lexical
overlap. §1 to §5 are valuable without it, and it can ship a release later behind its own
bump if the parity cost is the sticking point (Open questions).

### 7. Migration

No authored file has to change. The key is new and optional, and a corpus that writes nothing
is checked exactly as before.

The four existing spellings move without a rewrite. allen-county-ohio adds
`alias_properties: [also_known_as]` to `organization` and `person`, and
`alias_properties: [former_names]` to `place`, and the private corpus adds
`alias_properties: [name_variants]`. That is four class files. It is a statement that the
property already means this, and the lints and the RDF export then read 35 nodes' worth of
names with no instance touched. A class that flags one of those properties `retrievable:`
today takes the flag off in the same edit, since `alias-declaration-invalid` reports the pair
(§4). Before §6 ships that takes the names out of the vector, so such a class adopts
`alias_properties:` with §6 and not before it.

A corpus that wants one spelling can rewrite later; a `migrate` step for that is not in v1
because a migration trips twelve registrations and the corpus does not need it to work.

### 8. Not in v1

- **Resolving a link or a prose reference by alias.** An edge target stays a path, and a
  prose link stays an id. An alias that silently redirected a link would make an edit to one
  node change what another node says.
- **Per-entry language.** `kind` is the only classification, and a language tag is a second
  axis nobody has asked for.
- **A warehouse column.** `export --format warehouse` is unchanged. A link table cannot hold
  a list without a decision RFC-0049 has not made.
- **Alias inheritance** from a class to its instances, or between classes.
- **Dependency corpora resolving each other's class aliases.** A class argument resolves
  against this repository's classes. Retrieval over a dependency's nodes is unchanged.
- **A rewrite of the four existing spellings** (§7).

### 9. Build order

1. `Aliases::read`, the normalisation, `alias_properties`, the schema entries, and
   `alias-declaration-invalid`. The SDK readers and the parity bump land here.
2. `alias-collides`, with its class and instance scopes.
3. Class-argument resolution in the MCP surface and `retrieve --class`, with
   `class_resolved_from`. `aliases` in `get_node` and the class listings, and `matched_alias`
   on a `retrieve` hit. All three fields land together, so this takes the one MCP contract
   bump.
4. `export-rdf` in both renderers.
5. Editor completion.
6. The embedding (§6): the embed text in every SDK, the `aliases` key in the witness, and
   the comparison in `space_disagreement`. It is alone in its release, with its own parity
   bump, if the parity cost is contested.

Steps 1 and 2 are the check registrations; the checks follow the registration list a new
`lint` check trips, and the check rationales are goldens that must be regenerated.

## What this does not touch

- **Edge resolution, node ids and slugs.** An alias is never an identity.
- **Keyword ranking.** BM25 is unchanged. A written alias was already in the haystack.
- **`prose:`, `retrievable:` and `required:`.** `alias_properties:` is a fourth axis beside
  them, and `alias-declaration-invalid` reports a property that carries both (§4).
- **#1911's similarity.** Only the exact collision is here.

## Migration & compatibility

Minor on every layer. A binary older than this one ignores `aliases:` and `alias_properties:`
as unknown keys, which the node schema and the class schema both permit, so a corpus that
adopts them stays readable. It loses the checks and the RDF labels until it upgrades. The
embedding bump (§6) is the only step that refuses anything. An index built by an older binary
is refused by this one because its witness has no `aliases` key, which is a comparison §6
adds, and the message is the existing rebuild one. An index built by this one is refused by
an older one by the rule RFC-0060 §2.5 already states, an unknown `format_version`.

## Alternatives considered

- **A convention only, for a declared property.** Cheapest, and it is the pre-existing state:
  four spellings, no check, no class form. It was the other half of #1905's question 1, and
  it is what `alias_properties:` keeps as a supported path, so the choice is not either-or.
- **Rename the four properties to one key by migration.** Clean and churns 35 instances in
  private corpora for nothing a reader needs. Rejected for v1, available later (§7).
- **Instances only.** What #1905's survey supported, and the narrower RFC. This one covers
  the class too on the request of a corpus owner. The class half can be dropped from this
  RFC without changing the instance half: it is §3's right column, one collision scope and one
  argument resolution.
- **A closed kind vocabulary larger than two** (`as-filed`, `trading-name`, ...). The "name of
  record" properties the survey found (`reported_name`, `name_as_filed`) record a source's
  spelling and not a synonym, so they are claims and not aliases. Two kinds are the ones
  that change an RDF predicate.
- **Plain strings only.** Smallest. It loses the former name's `skos:hiddenLabel`, and
  nothing about the entry could be added later without a second shape.

## Open questions

1. **Is §6 in this release?** It is the only step that fixes the vector arm and the only one
   that breaks every SDK's parity and every existing index. Recommended: yes, in one
   release, so the contract moves once.
2. **Does an exact alias hit re-rank?** A node whose alias equals the query may deserve to
   outrank one that mentions the phrase in prose. Reporting `matched_alias` first and
   measuring the queries that would change is the cheaper order.
3. **Does a class alias also gate the directory?** `corpus/company/` filled with instances
   while the class is `organization` could be reported by the existing orphan-directory
   finding with a "company is an alias of organization" hint. That would be an edit to an
   existing check's message, which is a golden, so it is left out until asked for.
4. **Is `alias_properties` worth a key** for four class files today? It is the only part with
   no use in a corpus that has no existing spelling.
5. **Do the aliases lead every passage of a long node?** §6 puts them in the first only,
   which leaves `split_passages` alone. A corpus of long nodes asked by abbreviation is the
   case that would show the cost, and none has been measured.
6. **Demand for the class half.** None measured in 19 corpora. A first read of the owner's
   corpus after it ships is the first data, and §3's right column is what would be removed if
   there is none.
