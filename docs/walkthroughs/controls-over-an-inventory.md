# Controls over an inventory

*One corpus's rules, read against another corpus's nodes, through a role that neither has to
rename anything for.*

The subject is [`examples/cloud-inventory/`](../../examples/cloud-inventory/README.md), the
inventory the [warehouse walkthrough](corpus-to-warehouse.md) uses. The rules are
`examples/fleet-controls`, a second example in this repository that cloud-inventory declares as
a path dependency. Every transcript is output from a run inside cloud-inventory, with
fleet-controls beside it. The design is
[RFC-0079](../rfcs/0079-rules-read-another-corpus-through-a-role.md); this page is its
reference case.

## The work, before either corpus

An organization has an infrastructure ownership policy. It says that everything the
organization runs has exactly one owner, that anything commissioned before the review date is
reviewed, and that the review reports how much each owner answers for. The policy says *asset*
and *owner*. It never says *instance*, *VPC* or *project*.

It also has an inventory, which says *instance*, *network* and *account* and never says
*asset*. The inventory was built to answer what the organization runs. Nobody built it to be
checked against a policy.

The usual way to apply the policy is to write it again in the inventory's terms: a query over
`compute-instance` that walks `owned-by`. That works once. The next inventory calls the same
things `vm` and `project`, and the policy is written a third time. Each copy now encodes one
reader's opinion of what an asset is as if it were the rule.

## The rule corpus

`fleet-controls` keeps the policy in its own words. Its controls are nodes of class `control`,
and each is written against a **role**, `.yidam/roles/fleet/role.toml`, which declares the
vocabulary a subject must supply:

```toml
[classes.asset.properties]
placement = { type = "string", description = "Where it runs." }
commissioned = { type = "date", description = "When it entered service." }

[classes.owner.properties]
reference = { type = "string", description = "How the owner is known outside the fleet." }

[relationships.holds]
from = "owner"
to = "asset"
```

There are three controls, one for each rule form:

| Control | `selects` | Also | Gives |
|---|---|---|---|
| `commissioning-review` | `asset[commissioned<2025-06-01]` | — | what is in scope |
| `single-owner` | `asset` | `judges: single-owner.rego` | a verdict per asset |
| `holdings` | `owner` | `measures: holdings.glu` | a count per owner |

None of them names anything the inventory would recognise. The CLI suite checks that in both
directions. No file under the role, and no control, contains a class, property or relationship
name the inventory's schema declares. The inventory's schema declares none of the role's terms.

A rule corpus can test its controls with no inventory installed. The role carries two
**fixtures**, small fleets written directly in the role's vocabulary. `intersect check`
evaluates every control against each of them and tests the law: renaming every id and every
term must change no answer.

<!-- transcript-default-build -->
```console
$ yidam intersect --root ../fleet-controls check
role `fleet`: A fleet of assets, each answered for by an owner.
  control/commissioning-review
    orphan: asset/a1
    shared: asset/a1
  control/holdings
    orphan: owner/o1
    shared: owner/o1, owner/o2
    measures declined: The typed calculator arm is compiled out of this binary. It is evaluated by a build carrying `--features calculators-gluon`, which RFC-0042 keeps outside the default set because it costs 71 packages and +6.8 MB on the binary `install.sh` downloads — so this declaration is correct and this build is not the one that runs it
  control/single-owner
    orphan:
      asset/a1  satisfied
      asset/a2  violated
    shared:
      asset/a1  violated
      asset/a2  satisfied

passed
```

`orphan` has an asset nobody holds, and `single-owner` fails it. `shared` has an asset two
owners claim, and fails that one. `holdings` gives a count only in a build with the typed
calculator arm. In the default build it says so and is not a failure.

## The binding

The inventory reads the rules through one file it authors,
`.yidam/intersections/controls.toml`. Its dependency on the rule corpus is one entry in
`.yidam/tonpa.toml`:

```console
$ yidam tonpa status
  [linked]         fleet-controls  → ../fleet-controls  (path, unpinned)
All 1 package(s) up to date.
```

The binding says which of the inventory's classes fill each role class, property by property,
and which edge is `holds`:

```toml
[layers.classes]
asset = ["compute-instance", "network"]
owner = ["account"]

[layers.properties.asset.compute-instance]
placement = "zone"
commissioned = "created"

[layers.properties.owner.account]
reference = "account_id"

[layers.relationships.holds]
relationship = "owned-by"
direction = "reversed"
```

Three things in it are decisions the policy could not make:

- **A network is an asset.** The policy is silent on whether something machines run *on* is
  something the organization runs. This inventory says yes. Another could say no, and neither
  would be wrong.
- **`holds` is `owned-by` read backwards.** The role writes the edge from the owner. The
  inventory writes it from the instance and the network. `direction = "reversed"` says so,
  and the loader checks that every asset class declares the edge.
- **Only instances have a zone and a creation date.** `placement` and `commissioned` are
  bound for `compute-instance` and left unbound for `network`.

No class and no node in the inventory changed. The two files above are the only ones this
reading added to it.

## The run

<!-- transcript-default-build -->
```console
$ yidam intersect run controls
controls: subject `.` (local), layer `fleet-controls` role `fleet` (unpinned)

  control/commissioning-review  partial (unasked: network)
    compute-instance/api-host
    compute-instance/build-runner

  control/holdings  aligned
    account/platform-prod
    account/workloads-prod
    measures declined: The typed calculator arm is compiled out of this binary. It is evaluated by a build carrying `--features calculators-gluon`, which RFC-0042 keeps outside the default set because it costs 71 packages and +6.8 MB on the binary `install.sh` downloads — so this declaration is correct and this build is not the one that runs it

  control/single-owner  aligned
    compute-instance/api-host  satisfied
    compute-instance/build-runner  satisfied
    network/platform-default  satisfied
    network/workloads-main  satisfied

  gaps:
    unbound-term  asset.commissioned  on network  (control/commissioning-review)
    unbound-term  asset.placement  on network
```

Read it control by control.

`commissioning-review` is **partial**. It asks a question about `commissioned`, and the
binding gave networks no such property. The report does not guess. It applies the query to
the instances, where it can be asked, and lists `network` as unasked. Both instances predate
the review date. `build-runner` is dated only to its month, `2024-03`, and that still
compares.

`single-owner` is **aligned**. Every asset, instance or network, is owned by exactly one
account, so each is satisfied. The verdict comes from a Rego module that has only ever seen
`asset`, `owner` and `holds`.

`holdings` selects both accounts. In a build with the typed arm it counts two assets each:
one instance and one network. This build declines the count and says why.

The gaps say what the binding cost. `asset.placement` and `asset.commissioned` are unbound on
`network`, and the report names the control each one cost. `placement` costs no control,
because none asks about it yet.

`run` passes over gaps. `check` does not. A host that wants its binding to be complete can
gate on it:

<!-- transcript-default-build -->
```console
$ yidam intersect check controls
controls: subject `.` (local), layer `fleet-controls` role `fleet` (unpinned)

  control/commissioning-review  partial (unasked: network)
    compute-instance/api-host
    compute-instance/build-runner

  control/holdings  aligned
    account/platform-prod
    account/workloads-prod
    measures declined: The typed calculator arm is compiled out of this binary. It is evaluated by a build carrying `--features calculators-gluon`, which RFC-0042 keeps outside the default set because it costs 71 packages and +6.8 MB on the binary `install.sh` downloads — so this declaration is correct and this build is not the one that runs it

  control/single-owner  aligned
    compute-instance/api-host  satisfied
    compute-instance/build-runner  satisfied
    network/platform-default  satisfied
    network/workloads-main  satisfied

  gaps:
    unbound-term  asset.commissioned  on network  (control/commissioning-review)
    unbound-term  asset.placement  on network

failed: a norm was refused, or the binding left a gap
```

## What the reference case found

RFC-0079 left three questions for this example to answer, or to say it could not.

- **Whether values need a crosswalk (open question 3).** None of the three controls compares
  an enumerated value. They select by class and by a date, and judge and count links. That is
  weak evidence that renaming terms is the feature and value crosswalks the follow-up. Three
  controls from one policy is a small sample.
- **Whether a fixture should carry its expected rows (open question 6).** These fixtures do
  not. The verdicts have tests in `single-owner_test.rego`. The expected rows of the whole
  reference case, including the count, are asserted in the CLI suite. A rule corpus with no
  suite of its own would have no test of a measure's number, and that is the gap the question
  names.
- **Whether the overlap listing is useful (open question 5).** This example cannot say. It
  has one layer.

## What this example does not show

- **Two layers, and precedence between them.** The binding has one layer. Two rule corpora
  read against one inventory are tested over scratch repositories in the CLI suite. So is
  precedence between two layers' quantities on one node, which marks the `over` side's rows.
- **A pinned rule corpus.** The dependency is a live path, so the layer reports `unpinned`. A
  pinned layer, its lock field and a fetched bundle are also suite-tested. A live path inside
  this repository cannot be pinned to a commit of its own.
- **A landed record.** `intersect run --land` refuses a live path layer by name, for the same
  reason.
