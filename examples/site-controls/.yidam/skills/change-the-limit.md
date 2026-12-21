---
name: change-the-limit
description: How to change the site's limit, or add a second limit, so that every inventory read against the site role sees the new number and nothing else moves.
status: built
---

# Changing the limit

The limit is a property of the rule `custody-limit`, not a line of `spare.glu`. Changing it is
an edit to one node.

## 1. Edit the number where the rule holds it

Set `limit` on `corpus/rule/custody-limit.yml`. It must be a finite number; anything else is a
load error that names the rule and the property. Update the description in the same edit, so
the prose and the number say the same thing, and keep the source link.

## 2. Leave the script alone

`spare.glu` reads `limit` from each selected custodian's signal row. It holds no number of its
own. A script that needed a new number would need a new parameter in `role.toml` first,
declared under `[norms.parameters]` with `type = "number"`.

## 3. A second limit is a second rule

A limit for a different kind of resource is a second `rule` node naming the same script with
its own `limit`. Two rules, one formula, reviewed once.

## 4. Run `yidam intersect check` here

It evaluates the rule over `.yidam/roles/site/fixtures/` and prints the limit it was passed
beside each custodian's spare. An inventory that reads this corpus sees the rule's node hash
move and its quantities change, and nothing else.
