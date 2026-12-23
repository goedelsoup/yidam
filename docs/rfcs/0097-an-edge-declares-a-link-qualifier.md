# RFC-0097 — An edge declares a link qualifier

- **Status:** Implemented
- **Surface:** `check edge-qualifier-invalid`, `check edge-qualifier-value`
- **Track:** I80
- **Relates to:**
  - #2496, which this answers in its small form. §7 lists what it leaves out.
  - RFC-0072 (an edge declares how many) and RFC-0089 (an edge declares it never loops). This
    is a third thing an edge entry may say. It reads `direction` as they do.
  - RFC-0018 (the query surface). A hop gains a filter, which that RFC did not have.
  - RFC-0084 (a step counts its links). A count belongs to a node, and this belongs to a link.
  - RFC-0031 (qualified claims). It uses *qualifier* for the scope of a claim. This RFC says
    *link qualifier* wherever the two could be confused. The key in the file is `qualifiers`.
- **Versioning layers touched:**
  - **CLI.** `lint` gains two checks at Error (§3), and `query` a filter on a hop (§4).
  - **Class and node schemas.** The editor schema of a class file admits `qualifiers`. The
    editor schema of a node admits the names its corpus declares (§5).
  - **MCP contract.** 0.63.0: `query`, `pack` and `estimate` take the new text (§6).
  - **SDKs, reports, warehouse export, prelude workflow.** None. `GRAPH.md` names the checks.
- **Downstream reference case:**
  - `yidam/cli/tests/suite/link_qualifiers.rs`: agencies that permit sites, where a permit is
    pending, issued or revoked.

## Summary

An `edges:` entry may declare `qualifiers:`. Each is a name and a closed list of strings. A link
of that relationship may then carry `<name>: <value>`. `lint` holds the value to the list, and
`yidam query` follows only the links that match: `agency -permits[status=pending]-> site`.

## Problem

Some facts belong to a link and to neither of its ends. A permit is pending at one site and
issued at another, for one agency. Before this RFC a corpus had three ways to write that:

- **A node for the link.** It is right when the link has a life of its own, with a date, a
  source and a description. For one word it is a class, a file and two edges per link.
- **A relationship per value**, `permit-pending` and `permit-issued`. A question about permits of
  any status then has to name them all, and a change of status is a change of relationship.
- **`note:`**, which is prose, so nothing checks or filters it.

Writing the key on the link was no way at all. Until #2440 it passed every check and was read by
nothing. Since then `edge-key-undeclared` has warned, and its own rationale said that a class
could not declare one.

## Proposal

### 1. The declaration and the link

```yaml
# agency.ont.yml
edges:
  - relationship: permits
    target: site
    direction: out
    qualifiers:
      - name: status
        values: [pending, issued, revoked]
```

```yaml
# agency/epa.yml
links:
  - target: ../site/mill.yml
    relationship: permits
    status: pending
```

An entry holds `name` and `values` and nothing else. The name is one `query` can write: letters,
digits, `-` and `_`, starting with a letter or `_`. It may not be a key every link has: `target`,
`relationship`, `note`, `claim_tag` or `source`. The values are a non-empty list of strings,
matched exactly as written.

A link that carries no qualifier is valid. There is no `required`, no default and no type.

### 2. Which declaration covers a link

Either end of a relationship may declare it, so a link is matched from both ends:

- An `out` entry on class C covers the links that C's instances write to `target`. An entry with
  no `direction` is read as `out`, as RFC-0072 §1 reads it.
- An `in` entry on class C covers the links that `target`'s instances write to C.
- An entry with no `target` covers any class at that end.

A node's class is its directory's, as it is for `edge-cycle`. A link that resolves to no node is
covered by every declaration its relationship and author fit, since its other end is unknown.

A link may carry any name that a covering declaration gives. So one end may declare `status` and
the other `basis`, and a link may hold both.

**Two declarations of one name must agree.** When two of them cover the same links and list
different values, the ontology contradicts itself. Order is not a difference.
`edge-qualifier-invalid` reports the pair once, on the class file whose path sorts first, and
names the other. Until it is fixed, a link may hold a value from either list and a query may ask
for one. The alternative, the values both list, would report the class's mistake again on every
link that was right by the other end.

One end that declares a qualifier while the other says nothing is not a disagreement.

### 3. The checks

**`edge-qualifier-invalid`** (Error), on the class file. It reports a `qualifiers` that is not a
list; an entry with no name, or a name used twice in one entry, reserved or not writable in a
query; `values` that are missing, empty, repeated, blank or not strings; a key other than `name`
and `values`; and the disagreement of §2.

A fault costs only what it is about. An entry whose name can be read still declares the name, so
a broken `values:` is one finding on the class and none on the links.

**`edge-qualifier-value`** (Error), on the node. It reports a link whose value is outside the
list, and one whose value is not a string. An empty value is reported too: leave the key out.

**`edge-key-undeclared`** (Warning) is unchanged in what it does about any other key. It no
longer fires on a name a covering declaration gives. Where the class file at either end did not
parse, it says nothing about the link, because what that class declares is not known.

Both new checks are errors because nothing can fire them until a class writes the key.

### 4. The query

```text
agency -permits[status=pending]-> site
site <-permits[status=pending]- agency
```

**The text is unambiguous.** A hop is one token whose arrows are its ends, and the lexer already
keeps a bracket and its quoted strings whole. A relationship name may not contain `[`, so the
first one opens the filter. The arrows still mark where a hyphenated name ends. Every such text
was a `parse` rejection before, so no query that ran has changed its meaning.

The filter takes `=`, `!=` and `?`, and the or-absent `?` after an operator. The rule for absence
is the one for a node's property: a link without the key matches only when `?` asks. `~`, the
orderings and a degree are refused at parse time, since a value is one of a short closed list.

**`=` is exact.** On a node's property, `=` also matches a value that continues after the operand
with a `-`, which is how `2026-08` matches a day in August. On a closed list that would let
`issued` match `issued-with-conditions`, a different member of the same list.

**Predicates joined by a comma are about one link.** Where two links join the same two nodes, one
that passes is enough. Two links that each satisfy half of a filter do not satisfy it.

The names and values are checked against the declarations before anything is walked, from the
classes at both ends of the hop. No rejection code is added:

| Written | Answer |
|---|---|
| a name no covering declaration gives | `undeclared-property`, with a near miss or the declared names |
| `=` with a value not listed | `unsatisfiable-predicate`, with the list |
| `!=` with a value not listed | a `trivial-predicate` warning, and the answer |

A corpus with no class files checks nothing here, as it checks nothing elsewhere.

**Where the value is read.** The parsed link drops a key it does not name, and it is a public
type in three SDKs. So the executor reads the author's file a second time. It does this only for
a hop with a filter, only for a node with a link the hop would follow, and once per node. A
query with no filter reads nothing twice, and `lint` reads nothing twice for
`edge-qualifier-value` until a class declares a qualifier. `--at` hands the executor the files of
that revision, so both the value and its declaration are that revision's.

`edges_walked` counts the links that passed. When none did, `absence` keeps the code
`no-edge-from-here`, and its message says how many links the filter turned away.

### 5. The editor schemas

A class file's edge item is closed, so it gains `qualifiers`. A node's link item is closed too,
and one schema serves every class. `yidam schema` adds to it each name the corpus declares, with
every value any declaration gives. That is wider than `lint`: it cannot see which relationship a
name belongs to. It is never stricter. A corpus that declares none gets the file it got before.

### 6. The MCP tools take it, since contract 0.63.0

RFC-0084 added a predicate to the query text and took a contract bump for it, because the text
`query` accepts is part of what the contract freezes. This is a larger addition to the same text.
So `query`, `pack` and `estimate` first kept answering a filtered hop with the code `parse`, as
they did before. Contract 0.63.0 (2026-12-23) takes it, with the CLI's reading and the CLI's
refusals. No executor changed.

### 7. Not in v1

- **The SDKs.** `CorpusLink` in Rust, Python and TypeScript drops the key, as before.
- **The warehouse and TextQL exports** and the `yidam graph` report, which do not carry the
  declaration or the value.
- **`--select`**, which projects a node's fields and has no name for a link's.
- **`gather` and `intersect`.** A correspondence maps classes, properties and relationships. A
  filtered hop is reported as unaligned, because dropping the filter would ask a wider question.
- **A property type, a default, a required flag or free text** on a qualifier.

## What this does not touch

- **`note`, `claim_tag` and `source`**, which every link may carry.
- **`cardinality:` and `acyclic:`.** Both are counted and walked over links whatever they carry.
- **`edge_policy:`.** A qualifier licenses nothing. It describes a link the class already allows.

## Migration & compatibility

The key is new and optional, so every corpus lints and answers as it did.

An older `yidam` ignores `qualifiers:` in a class file. Its `lint` warns `edge-key-undeclared` on
each link that carries one, which does not gate, and its `query` refuses the filter as `parse`. An
older editor schema underlines both.

## Alternatives considered

- **Take the values both ends list, rather than either.** §2 says why not.
- **Make one end the owner.** RFC-0072 and RFC-0089 let either end state a bound, and a reader of
  one class file should not have to learn a different rule for a third key.
- **Put the filter on the step**, as `site[@status=pending]`. A step may be reached by one hop and
  left by another, so it would have to say which link it meant.
- **Put it after the arrow.** `-permits->[status=pending]` reads as a filter on the next step.
- **Reuse `=` as a node has it.** The prefix rule is for dates, and §4 says what it would do here.

## Open questions

1. ~~Whether the MCP tools should take the filter.~~ **Answered 2026-12-23: yes**, in contract
   0.63.0. §6 carries it.
2. **Whether `yidam diff` should report a changed qualifier.** It names a link by its relationship
   and its target, so a permit that goes from pending to issued is no change to it today.
