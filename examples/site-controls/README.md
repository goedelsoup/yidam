# site-controls

*A worked yidam corpus: a site's own rule, read against an inventory beside a group's policy.*

One rule, one purpose, one catalog source, two decision records, one skill, and one **role**,
`site`, with a gluon calculator and one fixture. It is the second rule corpus the
[two-ceilings walkthrough](../../docs/walkthroughs/two-ceilings-over-one-inventory.md) reads
against `examples/cloud-inventory`, beside `examples/fleet-controls`.

## The domain, in one paragraph

A site that runs part of a group's infrastructure keeps a rule of its own: a custodian keeps
one resource, so that whatever a lost custodian kept can be handed over within a shift. The
group's policy allows more per owner. The site's rule is written in its own words — custodian,
resource, keeps — and holds its limit as a number on the rule, which the rule's formula reads.

## The shape of it

```text
.yidam/
  corpus/
    rule.ont.yml              purpose.ont.yml
    rule/                     purpose/
      custody-limit             recoverability
  roles/site/
    role.toml                 custodian, resource, keeps, and the parameter limit
    spare.glu                 the quantity custody-limit names, from its limit
    fixtures/handover.toml    one custodian at the limit, one over it
  catalog/site-custody-rule.md
  decisions/the-limit-is-held-by-the-rule.yml
  decisions/a-second-authority-is-its-own-corpus.yml
  skills/change-the-limit.md
```

## One rule

| Rule | `selects` | Also | Gives |
|---|---|---|---|
| `custody-limit` | `custodian` | `measures: spare.glu`, `limit: 1` | the spare per custodian |

`yidam intersect check`, run here, evaluates it against the fixture with no inventory
installed and prints `limit=1` beside it. The measure needs a build with the typed calculator
arm (`calculators-gluon`), which the released binary has from `cli/v0.38.0`; a build without it
reports the measure as declined, which is not a failure.

## What is illustrative

The rule. No site's operating rules are quoted, and the limit is a placeholder.
