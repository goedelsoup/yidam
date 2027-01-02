# RFC-0093 — A restructuring is one command, and names its decision

- **Status:** Implemented
- **Commands:** `migrate promote`, `migrate move-property`, `migrate move-edge`, `migrate remove-property`, `migrate remove-edge`, `migrate split`, `migrate merge`, `migrate retire`
- **Track:** I76
- **Relates to:**
  - #2133, which this answers.
  - #2130 (parent epic, ontology evolution).
  - #2134, the class-revision skill and `propose` drafting. Neither is designed here.
  - RFC-0053 §2.2 (`migrate used-by`), the first migration that deletes lines. §2 keeps its
    rule: what a deletion loses is written into the record.
  - #1068, `decision-uncited`. §3 makes a migration record a citation of its decision.
- **Versioning layers touched:**
  - **CLI.** Minor per release that adds operations. New subcommands of `migrate`, and one flag
    on the command itself. The five existing class-change operations now write a second file
    (§3), which is the one change to behaviour a corpus already has.
  - **Reports.** `migrate --format json` gains `decision` and `created`, and with the removals
    `removed`. `move-property --keep` adds `kept`. Each is absent when empty.
  - **Prelude.** The table in GRAPH.md "Changing a class" names the new operations.
  - **MCP contract, bundle format, lock, SDKs' parity functions, class schema.** None. The
    operations write ontologies that are already legal.
- **Downstream reference case:**
  - `civic-infrastructure` `ae2e572`, `travel-demand` `1d4370b` and `33c0c26`, and
    `urban-environment-health` `93a517c`: three promotions of a `parameters` list.
  - `grindcore` `e7e1210`, `d754257`, `406ae11` and `623ac6b`: an edge moved, a property
    moved, a property withdrawn and an edge withdrawn.
  - `city-engine` `c315b96a`: 67 mirrored class files removed.

## Summary

`yidam migrate` can rename a class, rename or retype a property, rename a value and re-target an
edge. It cannot restructure. This RFC adds the operations corpora have performed by hand:
promote a property to a class, move a property or an edge between classes, remove either, and
split, merge or retire a class. Each rewrites the instances and writes one migration record.

Every operation that changes a class now names a decision record too. `--decision <id>` names
one that exists. Without it, the command drafts one whose rationale is an `[open]` claim.

## Problem

Across nineteen corpora there are twelve hand-done `migrate:` commits that touch a class file.
Not one was done with the command, because the restructuring in each had no command.

**The hand-done form is several edits that must agree.** `civic-infrastructure` turned the
`parameters` lists on its models into 11 nodes. That took a new class, 11 files, three links in
each, a deletion from three instances and a deletion from the class. `travel-demand` did the
same work in two commits, so between them each parameter was stated twice.

**The values are the part a person gets wrong.** A `-0.00920` that is parsed and written back is
`-0.0092`, and has lost a significant figure. The lists were also unread by every check. In
`travel-demand` a bad source name, a bad evidence tag and a number written as text had all passed,
because nothing looks inside an untyped list.

**No restructuring left the pair.** GRAPH.md asks for a migration record and a decision record,
read together. Of 182 commits touching a class file, 56 carry a decision and none carries a
migration record.

## Proposal

### 1. The operations

| Subcommand | Changes |
|---|---|
| `promote <class> <property> <to>` | each entry of a list property becomes a node of class `<to>`, linked back to the node that held it, and the property goes |
| `move-property <from> <property> <to>` | the declaration moves, and each value moves to the linked instance of `<to>` |
| `move-edge <from> <relationship> <to>` | the declaration moves, and each link moves to the linked instance of `<to>` |
| `remove-property <class> <property>` | the declaration, and the value on every instance |
| `remove-edge <class> <relationship>` | the declaration at both ends, and every link that uses it |
| `split <class> <new> <instance>…` | `<new>` is declared as `<class>` is, without its `aliases:`, and the named instances become its instances |
| `merge <class> <into>` | every instance of `<class>` becomes one of `<into>`, and `<class>` goes |
| `retire <class>…` | a class with no instances goes, with every edge declared at it |

They share the rules `migrate` already keeps. Every rewrite is a line edit, so comments and key
order survive. A line the parse can see and the scan cannot place is a refusal. The plan is
printed by `--dry-run`, and a blocked plan writes nothing. Before a rewritten file is written, it
is parsed again and compared with what the operation meant to leave there.

They land in the order of the table, in more than one release if need be.

### 2. What `promote` does

```sh
yidam migrate promote model parameters parameter --name-from symbol --cites source
```

For each entry of `parameters` on each `model`, this writes
`parameter/<owner>-<slug of the symbol>.yml`. The new node holds:

- **`label:`**, the entry's `name`, or the naming key where the entry has no `name`;
- **`properties:`**, the entry's other keys, with every value's bytes as written;
- **`links:`**, `instance-of` the class, `parameter-of` the owner, and with `--cites <key>` a
  `cites` link to the catalog entry that key names;
- **`description:`**, one drafted sentence saying which list it came from, tagged `[open]`.

Then the property leaves every instance and the class. The relationship is `<to>-of` unless
`--link` names another. `--map <key>=<property>` renames a key on the way. `--also <class>` adds a
second class holding the same list. `urban-environment-health` needed that: its 36 entries sat on
two classes.

**The target class may exist or not.** Where it does not, it is drafted from the entries: each key
becomes a property, typed by what every value satisfies, and the back edge is declared. A key that
some entries lack is drafted `required: false`. Where the class exists, the entries are held to it.
A key it does not declare is a refusal, and so is a value its type does not admit. A quoting-only
difference is rewritten, as `retype` does. A `required` property no entry supplies is reported as a
violation, because only an author can supply it.

**A null is not carried.** An absent key and a null say the same thing to every reader, but the
null was written by somebody. The drafted description names it as `[open]`.

#### An entry with no natural name

**It is refused.** The report lists each such entry by file and line, and nothing is written. The
same holds for two entries whose names give one filename.

The alternative is an ordinal: `aashto-1993-3.yml`. A node's filename is its identity. Every link,
every `moved-from:` and every citation from another corpus is spelled with it. An ordinal is a
position in a list the same command deletes, so the name would refer to nothing from the moment it
existed. It would also be cheap to accept and expensive to undo, since correcting it later means a
rename for each node.

The refusal costs little in practice. Every entry in the three promoted corpora had a `name`, and
`--name-from` covers the corpora that chose a shorter key. An entry that is plain text names itself.

#### What `promote` leaves to the author

It does not choose what a class means. `travel-demand` gave its parameters a `distribution` and a
`basis` that no list had held, and `urban-environment-health` split one range into two nodes and
declined to carry three unsourced entries. Those are judgments, and they are ordinary edits to
make before or after. A README for the class and any capability that read the list are also left.
The report names each markdown file that spells the property.

### 3. The decision record is drafted, and the draft is reported

Every class-change operation takes part, the five existing ones included. The flag sits on
`migrate`, beside `--dry-run`:

```sh
yidam migrate --decision parameter-class promote model parameters parameter
```

- **Named.** The id must be a record in `.yidam/decisions/`. An unknown one is refused.
- **Not named.** `.yidam/decisions/<the migration record's stem>.yml` is drafted. Its `summary`,
  `context` and `decision` say what was done, which the command knows. Its `rationale` is
  `[open]` and says that nobody has written it yet.
- **Either way** the migration record gains `decision:`, spelled as a path. `decision-uncited`
  reads a path as a citation, so the record is cited as soon as it exists.

**Why not refuse.** A refusal asks for the argument at the moment a person has the least to say
about it. The likely answer is a file with a placeholder in it, and one that no reader can tell
from an argument. It would also break five commands that work today.

**Why not only report.** That is the present state: GRAPH.md asks for the pair in a sentence. In
182 commits it produced the pair zero times. A line of output is weaker than a sentence in a
document the author has read.

**What a draft must not do is look finished.** The rationale is the part a decision record exists
for, and it is the part a command cannot know. So the draft says `[open]` there, in the form every
other reader of the corpus already understands as a question. The command prints the draft's path
and says what is missing.

**A second run gets its own pair.** One operation can run twice over a corpus: a merge, a split
that undoes it, and the merge again. The first record may hold the only copy of what that run
deleted, and the first decision argues for that run. So a record is never written over. The second
run takes `-2` for its record and its decision.

The operations that migrate data rather than a class (`references`, `findings`, `routes`,
`scaffold`, `locations`, `pins`, `used-by`) have no decision to name. `--decision` with one of
them is refused.

#### A run that stops partway loses nothing

A restructuring writes, creates and deletes files as one change, and a filesystem has no such step.
A full disk or a kill can land between any two. So the order is chosen by what each leaves:

1. The migration record is written first, marked `unfinished: true`. It holds every file about to
   change or go, whole, under `before:`, and names each new one under `creating:`.
2. Every new text is written in full to a temporary file beside its target. A full disk fails here,
   and the run deletes the temporaries and the record.
3. The temporaries are renamed into place. Deletions come after the last of them.
4. The finished record is renamed over the unfinished one, without the three keys above.

A record that is still marked is a run that stopped, and it says how to undo it. One that is not
marked is a run that finished.

**The next migration refuses until that is done.** A killed run prints nothing, so the next command
is the first that can say it. Left to run, it would take the name `-2` and plan over half-changed
files. So every operation reads the records first, whichever one stopped. A marked record refuses it,
and the refusal repeats the steps. A dry run is refused too, because it would print a plan for a
corpus nobody wrote.

A record that does not parse also refuses. These files are written whole, so something else changed
it, such as a merge conflict. Read as finished, it could hide a run that stopped. A record from a
version before the mark has no mark, and it was written last, so it reads as finished.

`yidam doctor` fails on the same records, for whoever does not run `migrate` again soon. It reads
them with the same code. `lint` stays silent: it judges the corpus, not an interrupted command.

**An uncommitted file does not block the run.** Blocking would ask git to hold what the order above
already holds: each original is on disk or in the record at every point. Afterwards, a deleted
value is under `removed:` as its source text, and a moved file's text is at its new path. A block
would also refuse the second of two migrations made before one commit, which is how a corpus tries
one and undoes it.

### 4. Moves follow a link, and refuse where there is a choice

A property that moves from `scene` to `band` has to land on some band. Each value goes to the one
instance of `<to>` that its owner is linked with. Where there is none, or more than one,
`--assign <from>=<to>` names it, and a plan with an unassigned value is refused.

`grindcore` is the evidence for refusing. Its Birmingham scene had three bands, and the commit
exists because one `lineage` had been standing for all three. Copying the value to each would have
written the error the commit removes. `--keep` leaves the declaration and any unassigned value on
the class it came from, which is what that commit did. The report lists each instance that kept
its value, and why.

An edge moves the same way. The link's target is respelled for its new file, and the mirror
declaration at the other end follows. An edge declared `direction: in` is refused, naming the class
that authors it.

### 5. A removal says what it removed

`remove-property` and `remove-edge` delete values that may exist nowhere else. Each one is printed
by the dry run and written into the migration record under `removed:`, by node. It is kept as
source text. Parsed and printed again, `coef: -0.00920 # surveyed twice` would lose its last digit
and its comment, which is the reason these operations edit lines. A move that drops an item because
an equal one is already there records it the same way. A property that a
metric reads is refused until the metric goes. `remove-edge --target <class>` narrows a removal to
one of the classes a relationship is declared at. `merge` and `retire` keep a deleted class file
there whole.

### 6. Split, merge and retire are built now

The other operations are measured and these are not. No corpus has split or merged a class. The
nearest event is `city-engine` removing 67 mirrored class files. That is an argument for waiting,
and it loses to three others.

**The absence is not evidence that nobody wanted to.** All twelve hand-done migrations were small:
one property, one edge, one list. Splitting a class by hand means a new directory, a move and a
new `class:` for each instance, every inbound link, and every edge declaration that named the old
class. The largest operation is the one a person is most likely to abandon, and an abandoned one
leaves no commit to count.

**Most of the work exists.** A class rename already moves instances, rewrites inbound links, and
writes `moved-from:` so that ages carry. A merge is that, into a class that already exists. A split
is that, for some of the instances. What is new is deciding which declarations hold afterwards.

**Inbound links were not all of it (#3461).** As built, all three left a Markdown link, a `cites:`
entry and a `references:` entry on the old path, and `lint` reported each one. They now follow every
reference that [`rename` does](0014-node-rename.md), and name the lines they leave. A merge does not
follow a link to the class file it deletes, because `<into>` is not what the link was about.

**An alias is one class's name (#3182).** As built, a split copied `aliases:` too. Each name was then
two classes' and `lint` failed. The old class now keeps its aliases, and `<new>` is written without
any. An alias of the old class that is `<new>` is dropped. A split is refused where a third class
declares `<new>` as an alias. So is a promotion that would draft a class under such a name.

**The refusals are where the risk is, and they are cheap to state.** A split names its instances
and never infers them. A merge is refused where the two classes declare one property with two
types, where an instance carries a property `<into>` does not declare, or where two filenames
collide. It is refused too where a link that some declaration covers would be left with none. That
is a link an instance of `<class>` writes, or one another class writes at it. The class that writes
a link is read as the gate reads it: any entry for the relationship counts, whichever way it runs.
A retire is refused while an instance exists, or while a node links to the class file.

They come last, so a corpus that needs one of the measured operations does not wait on these. If
the next cohort report shows none used, that is the evidence to stop extending them.

## What this does not touch

- **The class-revision skill and `propose`.** When to restructure is #2134's question. These are
  the commands it would name.
- **Meaning.** No operation writes a definition, a rationale or a value nobody had written.
- **Other corpora.** A dependent that links into a class changed here learns of it the way it does
  today, from its lock and its own gate.
- **`grindcore`'s property renamed with a change of meaning.** `migrate property` renames it, and
  the change of meaning is an edit to the description. The decision record is where it is argued.

## Migration & compatibility

Nothing a corpus has written changes. The five existing class-change operations write one more file
than before, a decision draft, unless `--decision` names one. A script that commits
`.yidam/migrations/` and `.yidam/corpus/` by path has to add `.yidam/decisions/`. The upgrade note
says so.

## Alternatives considered

- **A migration file in a declarative language, applied by one command.** It would cover any
  restructuring. It would also be a second language for describing a class, and the corpora needed
  eight verbs.
- **`promote` leaves the list in place, and a second command removes it.** `travel-demand` worked
  this way by hand. Between the two commits every parameter was stated twice, with nothing holding
  the copies equal.
- **An ordinal, or a hash of the entry, for a nameless entry.** §2 gives the case against the
  ordinal. A hash is stable, and it is a name no person can read or type.
- **A `[verified]` or untagged draft rationale.** It would be counted among the arguments the
  corpus has made.

## Open questions

- Should a drafted rationale left `[open]` come due? The existing clocks read nodes, and a decision
  record is not one. This waits for a corpus that has left some.
