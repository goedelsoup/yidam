# Two ceilings over one inventory

*Two rule corpora each set a ceiling on the same accounts. The report gives both numbers, says
which one the host goes by, and changes neither.*

The subject is [`examples/cloud-inventory/`](../../examples/cloud-inventory/README.md), the
inventory the [controls walkthrough](controls-over-an-inventory.md) reads against one rule
corpus. Here it is read against two. The first is `examples/fleet-controls`, a group's
ownership policy. The second is `examples/site-controls`, a site's own rule. Both are path
dependencies of the inventory, and every transcript is a run inside cloud-inventory with both
beside it. The design is
[RFC-0087](../rfcs/0087-a-formula-reads-its-parameters-from-its-norm.md), and this page is its
reference case.

With nothing installed, you can browse [the inventory](https://goedelsoup.github.io/yidam/main/corpora/cloud-inventory/), [the group policy](https://goedelsoup.github.io/yidam/main/corpora/fleet-controls/) and [the site rule](https://goedelsoup.github.io/yidam/main/corpora/site-controls/) as pages.

<details>
<summary>Runnable example · Set up cloud-inventory locally</summary>

[Install the CLI](../installation.md). Start in a new, empty directory outside your projects. Use a shell with Git identity configured.

```sh
git init -q -b main cloud-inventory && cd cloud-inventory
yidam init --example cloud-inventory
(cd .. && git init -q -b main fleet-controls && cd fleet-controls && yidam init --example fleet-controls)
(cd .. && git init -q -b main site-controls && cd site-controls && yidam init --example site-controls)
```

The final two commands put the group and site policies beside the inventory.
Use a [build with all features](../installation.md#build-with-all-features) for the calculated limits. The default build reports which measures it skips. Run the walkthrough commands from `cloud-inventory`.

</details>

## The work, before either rule

The group's policy says that no owner answers for more than three assets. A site that runs
part of the group's infrastructure has a rule of its own: a custodian keeps one resource, so
that whatever a lost custodian kept can be handed over within a shift.

The inventory has two accounts, and each owns one instance and one network. So each account
is under the group's ceiling by one and over the site's limit by one. Both numbers are right.
They answer to different authorities, and the inventory's owners have to say which one they
go by.

Before RFC-0087 the two numbers could only be written into the scripts that compute against
them, as a `3` in one formula and a `1` in another. There they are reviewed as lines of code,
with no claim tag and no source link. A report that printed both headrooms also had nowhere
to say which one the host follows.

## A ceiling is a number the rule holds

The group's ceiling is a control, `control/holding-ceiling`, in fleet-controls. The number is
a property of the control's node:

```yaml
class: control
label: holding-ceiling
properties:
  selects: owner
  measures: headroom.glu
  ceiling: 3
  claim_tag: verified
```

The role declares that a control may hold a `ceiling`, and that it is a number:

```toml
[norms.parameters.ceiling]
type = "number"
description = "The most assets one owner may answer for. A count."
```

`headroom.glu` is handed the ceiling on each selected owner's signal row, beside `selected`.
It counts the assets the owner holds and returns the ceiling less that count. It holds no
number of its own. The number is on a node, where it carries a tag and a source link like any
other claim, and the script is reviewed once.

The rule corpus checks its controls against its own fixtures, with no inventory installed.
In a build with the typed calculator arm, `holding-ceiling` prints the ceiling it was passed
above the headroom it gave each fixture owner:

<!-- transcript-gluon-build -->
```console
$ yidam intersect --root ../fleet-controls check
role `fleet`: A fleet of assets, each answered for by an owner.
  control/commissioning-review
    orphan: asset/a1
    shared: asset/a1
  control/holding-ceiling
    parameters: ceiling=3
    orphan:
      owner/o1  headroom=2
    shared:
      owner/o1  headroom=1
      owner/o2  headroom=2
  control/holdings
    orphan:
      owner/o1  assets_held=1
      summary: owners=1
    shared:
      owner/o1  assets_held=2
      owner/o2  assets_held=1
      summary: owners=2
  control/single-owner
    orphan:
      asset/a1  satisfied
      asset/a2  violated
    shared:
      asset/a1  violated
      asset/a2  satisfied

passed
```

## A second authority is a corpus of its own

The site's rule is in `examples/site-controls`. It is written in the site's words:
`custodian`, `resource` and `keeps`, in a role called `site`. It shares no term with the
group's `fleet` role. Its one rule, `rule/custody-limit`, holds `limit: 1` and names its own
formula, `spare.glu`, which returns the limit less what the custodian keeps:

<!-- transcript-gluon-build -->
```console
$ yidam intersect --root ../site-controls check
role `site`: A site's resources, each kept by a custodian.
  rule/custody-limit
    parameters: limit=1
    handover:
      custodian/c1  spare=0
      custodian/c2  spare=-1

passed
```

The site's rule is not a second control in fleet-controls. That corpus restates the group's
policy, and the policy does not say what the site says. Nor is it a rule the inventory writes
for itself. A corpus cannot be a layer over itself, and an inventory that wrote the site's
rule would be writing someone else's claim.

## The binding

The inventory declares both as path dependencies:

```console
$ yidam tonpa status
  [linked]         fleet-controls  → ../fleet-controls  (path, unpinned)
  [linked]         site-controls  → ../site-controls  (path, unpinned)
All 2 package(s) up to date.
```

It reads the two of them together through a second binding,
`.yidam/intersections/ceilings.toml`. The first binding, `controls.toml`, still reads the
group's policy alone, and is left as it is. The new binding has two `[[layers]]`, each bound
from the inventory's own classes. An account is the group's `owner` and the site's
`custodian`, and `owned-by` read backwards is the group's `holds` and the site's `keeps`:

```toml
[[layers]]
corpus = "site-controls"
role = "site"

[layers.classes]
resource = ["compute-instance", "network"]
custodian = ["account"]

[layers.relationships.keeps]
relationship = "owned-by"
direction = "reversed"
```

It ends with one `[[precedence]]` entry:

```toml
[[precedence]]
over = "fleet-controls:control/holding-ceiling"
by = "site-controls:rule/custody-limit"
because = "ruling/site-limit-prevails"
```

`because` names a node in the inventory, `ruling/site-limit-prevails`, of a class the
inventory added for its rulings. It says why the inventory goes by the site's limit: the site
is the one that has to hand an account's resources over. It is tagged and reviewed like any
other node.

## The run

<!-- transcript-gluon-build -->
```console
$ yidam intersect run ceilings
ceilings: subject `.` (local), layer `fleet-controls` role `fleet` (unpinned)
ceilings: subject `.` (local), layer `site-controls` role `site` (unpinned)

  fleet-controls:control/commissioning-review  partial (unasked: network)
    compute-instance/api-host
    compute-instance/build-runner

  fleet-controls:control/holding-ceiling  aligned
    parameters: ceiling=3
    account/platform-prod  headroom=1  preempted by site-controls:rule/custody-limit (because ruling/site-limit-prevails)
    account/workloads-prod  headroom=1  preempted by site-controls:rule/custody-limit (because ruling/site-limit-prevails)

  fleet-controls:control/holdings  aligned
    account/platform-prod  assets_held=2
    account/workloads-prod  assets_held=2
    summary: owners=2

  fleet-controls:control/single-owner  aligned
    compute-instance/api-host  satisfied
    compute-instance/build-runner  satisfied
    network/platform-default  satisfied
    network/workloads-main  satisfied

  site-controls:rule/custody-limit  aligned
    parameters: limit=1
    account/platform-prod  spare=-1
    account/workloads-prod  spare=-1

  overlaps (each norm meets one of another layer with no precedence between them; listed, not judged):
    account/platform-prod  fleet-controls:control/holdings, site-controls:rule/custody-limit
    account/workloads-prod  fleet-controls:control/holdings, site-controls:rule/custody-limit

  gaps:
    unbound-term  asset.commissioned  on network  (control/commissioning-review)
    unbound-term  asset.placement  on network
    unbound-subject-class  on ruling
    unbound-subject-class  on ruling
```

Read it from the top.

The header has a line per layer. Both are live paths, so both are `unpinned`.

`holding-ceiling` prints `parameters: ceiling=3` above its rows. Each account holds two
assets, so each has a headroom of `1`. Each of those rows is also **preempted**: the site's
rule measures the same account, and the host has said it follows the site there. The mark
names the site's layer and rule, and the host's reason.

`custody-limit` prints `parameters: limit=1`, and a spare of `-1` for each account. Its rows
carry no mark. They are the ones the host goes by.

Nothing was removed and no value changed. The group's headroom of `1` is still there beside
the site's `-1`. A reader who disagrees with the host's ruling still has both answers, and the
parameter each was computed with.

`holdings` counts the same two assets for each account, and is not marked. The entry names
`control/holding-ceiling`, not the whole layer. The next section shows what the layer's name
alone would do.

`overlaps` lists each account, with `holdings` and `custody-limit`. Those two norms of two
layers select the same node, and no entry stands between them. The report does not judge
whether they disagree. It lists the pair so that a reader can see where the binding has said
nothing.

`ruling` is an unbound subject class in each layer. Neither role has anything that a ruling
fills, and the gap says so once per layer.

The build `install.sh` downloads does not carry the typed calculator arm. It declines both
measures, so there is no number to mark, and it says why:

<!-- transcript-default-build -->
```console
$ yidam intersect run ceilings
ceilings: subject `.` (local), layer `fleet-controls` role `fleet` (unpinned)
ceilings: subject `.` (local), layer `site-controls` role `site` (unpinned)

  fleet-controls:control/commissioning-review  partial (unasked: network)
    compute-instance/api-host
    compute-instance/build-runner

  fleet-controls:control/holding-ceiling  aligned
    parameters: ceiling=3
    account/platform-prod
    account/workloads-prod
    measures declined: The typed calculator arm is compiled out of this binary. It is evaluated by a build carrying `--features calculators-gluon`, which RFC-0042 keeps outside the default set because it costs 71 packages and +6.8 MB on the binary `install.sh` downloads — so this declaration is correct and this build is not the one that runs it

  fleet-controls:control/holdings  aligned
    account/platform-prod
    account/workloads-prod
    measures declined: The typed calculator arm is compiled out of this binary. It is evaluated by a build carrying `--features calculators-gluon`, which RFC-0042 keeps outside the default set because it costs 71 packages and +6.8 MB on the binary `install.sh` downloads — so this declaration is correct and this build is not the one that runs it

  fleet-controls:control/single-owner  aligned
    compute-instance/api-host  satisfied
    compute-instance/build-runner  satisfied
    network/platform-default  satisfied
    network/workloads-main  satisfied

  site-controls:rule/custody-limit  aligned
    parameters: limit=1
    account/platform-prod
    account/workloads-prod
    measures declined: The typed calculator arm is compiled out of this binary. It is evaluated by a build carrying `--features calculators-gluon`, which RFC-0042 keeps outside the default set because it costs 71 packages and +6.8 MB on the binary `install.sh` downloads — so this declaration is correct and this build is not the one that runs it

  overlaps (each norm meets one of another layer with no precedence between them; listed, not judged):
    account/platform-prod  fleet-controls:control/holdings, site-controls:rule/custody-limit
    account/workloads-prod  fleet-controls:control/holdings, site-controls:rule/custody-limit

  gaps:
    unbound-term  asset.commissioned  on network  (control/commissioning-review)
    unbound-term  asset.placement  on network
    unbound-subject-class  on ruling
    unbound-subject-class  on ruling
```

The selections, the parameters and the overlaps are the same in both builds. Only the
numbers, and the marks on them, need the arm.

## Naming the norm, or the layer

An entry may name a layer alone on either side. That stands for the norm of the same name as
the other side's. Here is the same binding with `over = "fleet-controls"`:

<!-- transcript-setup -->
```sh
sed -i.bak 's|^over = "fleet-controls:control/holding-ceiling"$|over = "fleet-controls"|' \
  .yidam/intersections/ceilings.toml
rm .yidam/intersections/ceilings.toml.bak
```

<!-- transcript-gluon-build -->
```console
$ yidam intersect run ceilings
ceilings: subject `.` (local), layer `fleet-controls` role `fleet` (unpinned)
ceilings: subject `.` (local), layer `site-controls` role `site` (unpinned)

  fleet-controls:control/commissioning-review  partial (unasked: network)
    compute-instance/api-host
    compute-instance/build-runner

  fleet-controls:control/holding-ceiling  aligned
    parameters: ceiling=3
    account/platform-prod  headroom=1
    account/workloads-prod  headroom=1

  fleet-controls:control/holdings  aligned
    account/platform-prod  assets_held=2
    account/workloads-prod  assets_held=2
    summary: owners=2

  fleet-controls:control/single-owner  aligned
    compute-instance/api-host  satisfied
    compute-instance/build-runner  satisfied
    network/platform-default  satisfied
    network/workloads-main  satisfied

  site-controls:rule/custody-limit  aligned
    parameters: limit=1
    account/platform-prod  spare=-1
    account/workloads-prod  spare=-1

  overlaps (each norm meets one of another layer with no precedence between them; listed, not judged):
    account/platform-prod  fleet-controls:control/holding-ceiling, fleet-controls:control/holdings, site-controls:rule/custody-limit
    account/workloads-prod  fleet-controls:control/holding-ceiling, fleet-controls:control/holdings, site-controls:rule/custody-limit

  gaps:
    unbound-term  asset.commissioned  on network  (control/commissioning-review)
    unbound-term  asset.placement  on network
    unbound-subject-class  on ruling
    unbound-subject-class  on ruling
warning: .yidam/intersections/ceilings.toml: [[precedence]] over = "fleet-controls" and by = "site-controls:rule/custody-limit" preempts nothing: a layer's name alone stands for the norm of the same name in the other layer, and there is none. Name a norm on each side, as `<layer>:<norm>`.
```

Now nothing is marked. The site's rule is named `custody-limit`, and the group has no
`custody-limit`, so the entry pairs no norm. The last line, on stderr, says so.

`overlaps` now lists `holding-ceiling` too, because no entry stands between it and the site's
rule.

The two ceilings answer one question under two names, and only the host knows that. So the
binding names a norm on each side. A layer's name alone is enough where both corpora gave the
norm one name.

## What the reference case found

RFC-0087's Falsifier named two things this case could show.

- **Whether a formula needs more than numbers.** It did not. Both policies state their
  ceiling as a count, and both formulas are a count of links subtracted from that number. Each
  script is a copy of the other with one name changed. Neither needed a word, a date or a
  table. Neither needed its ceiling in a `judges` module either. Each policy says what its
  ceiling is, and neither says what follows from passing it, so a headroom is the honest
  report and a verdict would have been invented.
- **Whether matching by node marks rows that are not the same quantity.** It did, when the
  entry named the whole group layer: `holdings` was marked by a limit it does not measure.
  Since 2026-12-25 a layer's name alone pairs norms by name, so it no longer does
  ([RFC-0079](../rfcs/0079-rules-read-another-corpus-through-a-role.md#amendment--a-bare-layer-name-pairs-norms-by-name-2026-12-25)).
  A norm that returned both a count and a headroom could still not be split. Neither reference
  norm does, so RFC-0087's open question 4 is still open, and nothing here asks for it.

Two of RFC-0087's open questions were touched.

- **Units (open question 3).** Both ceilings are counts, and a count has no unit. The case
  says nothing about a ceiling in bytes.
- **Expected rows (open question 6).** The rule corpora's fixtures still carry inputs only.
  The rows on this page are asserted in the CLI suite, which is the gap the question names.

It also gives RFC-0079's open question 5 its first answer from two real layers. Over this
binding, `overlaps` is two lines, one per account. Each names the pair the host left
unranked: a count and the site's spare, which answer different questions. It reads as a record
of where the binding said nothing. It is short because the host wrote an entry for the pair
that mattered. A binding with no entry would list every account against three norms.

## What this example does not show

- **A pinned layer.** Both dependencies are live paths, so both layers report `unpinned`, and
  `intersect run --land` refuses them. The suite lands a record over two pinned layers.
- **A parameter in a verdict.** A `judges` module is handed no parameter in the first
  version.
- **A host that overrides a number.** A host supplies no parameter. A host that held a
  different ceiling would write it as a rule in a layer of its own, as the site did.
