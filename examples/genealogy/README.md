# genealogy

*A worked yidam corpus: four records, one woman, and a birth year the records do not agree on.*

Nine instances across three classes, two catalog sources, two decision records, one skill, and
a domain article sealed into the constitution at genesis. It is the
[genealogy seed set](../../samudaya/examples/genealogy/) after a bootstrap, and its one live
question is the one a genealogy program cannot hold: **two records disagree about when Ellen
Marbury was born, and the corpus does not choose.**

## Nothing here is real, and nobody here is living

**St Ivel's parish does not exist**, and neither does anyone named in it — the Marburys, the
Daces, the register entries and the census household are invented. A real dead person has
living descendants, and a corpus asserting contested things about parentage ships here to be
copied.

The **conventions** are real, and they are the transferable part: the fields of an English
parish baptism and marriage register entry, "of full age" meaning twenty-one or over, and the
columns of an 1881 census enumerator's book — name, relation to head, condition, age at last
birthday, occupation, birthplace.

The seed set's constraint holds: the most recent event here is the 1881 enumeration, well over
a century ago.

## The shape of it

```text
.yidam/
  constitution/
    identity-needs-two-lines.md         the article, from the seed set
    identity-needs-two-lines.rego       its rule, which `yidam lint` evaluates
    identity-needs-two-lines_test.rego  its cases, which `yidam lint` runs
  corpus/
    person.ont.yml       record.ont.yml              event.ont.yml
    person/              record/                     event/
      ellen-marbury        st-ivel-baptism-1849        birth-of-ellen-marbury
      james-marbury        st-ivel-marriage-1873       wedding-of-ellen-marbury-and-william-dace
      william-dace         census-1881-dace-household  enumeration-of-the-dace-household-1881
  catalog/st-ivel-parish-registers.md
  catalog/census-1881-enumerators-books.md
  decisions/a-marriage-is-an-event-not-an-edge.yml
  decisions/a-person-carries-nothing-a-record-could-contradict.yml
  skills/decide-an-identity.md
```

## What each piece is here to demonstrate

**A disagreement is a node.** `event/birth-of-ellen-marbury` carries both attestations — the
baptism register implying 1849, the census implying 1851 or 1852 — and is `[open]`. It says
which record is the stronger witness and why that is an argument rather than a resolution.
`yidam open-questions` lists it.

**A person carries nothing a record could contradict.**
[`decisions/a-person-carries-nothing-a-record-could-contradict.yml`](.yidam/decisions/a-person-carries-nothing-a-record-could-contradict.yml):
`person` declares a name and a claim tag, and nothing else. A birth year is the date of an
event, and records attest events — `record -attests-> event -involves-> person` is the only
path a fact takes into this corpus.

**The one claim a person node does make.** Each person is `[inference]`: that the records
linked to it by `identified-by` are about one person. No record asserts that, and
`person/ellen-marbury` names the two independent lines it rests on, as
[`skills/decide-an-identity.md`](.yidam/skills/decide-an-identity.md) asks.

**A marriage is an event, not an edge.**
[`decisions/a-marriage-is-an-event-not-an-edge.yml`](.yidam/decisions/a-marriage-is-an-event-not-an-edge.yml):
the classes carry a UFO alignment, and naming it is what forced the question — a wedding is an
`event`, the bond is a relator, and no record in this domain attests a relator. So the wedding
is modelled and the bond is entailed.

**A domain article, sealed at genesis.** `.yidam/constitution/` holds the seed set's one
constitutional augmentation, with its Rego rule and the rule's tests. `yidam lint` reads all
three from the genesis commit, runs the tests, and evaluates the rule against
`yidam sangha --format json`. This corpus has no sangha yet, so the rule has nothing to refuse;
its tests run on every lint regardless, and a broken rule is reported as
`domain-article-unproven`. An edit made after genesis is reported as `domain-article-edited`,
not obeyed.

## Running the gates

```sh
cp -R examples/genealogy /tmp/genealogy
cd /tmp/genealogy && git init -q && git add -A && git commit -qm "genesis: genealogy"
yidam graph-check     # 9 instances across 3 classes — all clean
yidam lint            # 0 finding(s), no errors — the article's tests ran
yidam open-questions  # the birth year
```

The commit matters here more than in the other examples: the domain article is read from the
genesis commit, so before there is one, lint reports the article as unverifiable rather than
evaluating it.

The walkthrough is
[docs/walkthroughs/genealogy.md](../../docs/walkthroughs/genealogy.md).
