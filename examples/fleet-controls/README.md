# fleet-controls

*A worked yidam corpus: an ownership policy written as rules another corpus is read against.*

Three controls, one objective, one catalog source, two decision records, one skill, and one
**role**, `fleet`, with a Rego module, a gluon calculator and two fixtures. It is the rule
corpus the [controls walkthrough](../../docs/walkthroughs/controls-over-an-inventory.md) reads
against `examples/cloud-inventory`.

## The domain, in one paragraph

An infrastructure ownership policy says that everything an organization runs has exactly one
owner, that anything commissioned before the review date is reviewed, and that the review
reports how much each owner answers for. It says *asset* and *owner* and never names a cloud.
This corpus keeps the policy in those words: the controls are written against a role, and an
inventory reads them by binding its own classes to the role's, in a file it authors.

## The shape of it

```text
.yidam/
  corpus/
    control.ont.yml           objective.ont.yml
    control/                  objective/
      commissioning-review      accountability
      single-owner
      holdings
  roles/fleet/
    role.toml                 asset, owner, holds
    single-owner.rego         the verdict single-owner names
    single-owner_test.rego
    holdings.glu              the quantity holdings names
    fixtures/orphan.toml      an asset nobody holds
    fixtures/shared.toml      an asset two owners hold
  catalog/fleet-ownership-policy.md
  decisions/norms-name-the-role-not-the-inventory.yml
  decisions/fixtures-are-inputs-not-expectations.yml
  skills/write-a-control.md
```

## One control per rule form

| Control | `selects` | Also | Gives |
|---|---|---|---|
| `commissioning-review` | `asset[commissioned<2025-06-01]` | — | what is in scope |
| `single-owner` | `asset` | `judges: single-owner.rego` | a verdict per asset |
| `holdings` | `owner` | `measures: holdings.glu` | a count per owner |

`yidam intersect check`, run here, evaluates each against both fixtures with no inventory
installed. `holdings` needs a build with the typed calculator arm (`calculators-gluon`); in
the default build it is reported as declined, which is not a failure.

## What is illustrative

The policy. No organization's register is quoted, and the review date is a placeholder.
