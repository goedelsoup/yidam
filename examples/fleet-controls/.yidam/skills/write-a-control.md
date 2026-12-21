---
name: write-a-control
description: How to add a control to the fleet role so that any inventory that binds the role can read it, and none has to be named.
status: built
---

# Writing a control

A control is a node of class `control`. It is read against inventories this corpus has never
seen, so everything below is about keeping it in the role's words.

## 1. Say what it applies to, in the role's vocabulary

`selects` is a query over `asset`, `owner` and `holds`. If the query you want needs a term the
role does not have, the role is missing something, and the fix is in `role.toml`, not in the
control. A control that names an inventory class is the failure the role exists to prevent —
see `decisions/norms-name-the-role-not-the-inventory`.

## 2. Decide whether it judges, measures, or only selects

A control that only says what is in scope carries `selects` alone. One that passes a verdict
names a Rego module beside `role.toml` in `judges`. One that reports a number names a gluon
script in `measures`. A policy sentence with no threshold is a measure: do not invent the
threshold to make it a verdict.

A number the policy sets, such as a ceiling, is a property of the control itself, declared
under `[norms.parameters]` in `role.toml` with `type = "number"`. The script reads it on each
selected node's signal row, beside `selected`. Any other property of the control never
reaches the script.

## 3. Write the module against the reduct, and its tests beside it

A judge sees selected ids and the reduct's nodes, each with a role class, role properties and
role links. It returns `satisfied` and `violated`; anything in neither is undetermined. Put
the cases in `<module>_test.rego`.

## 4. Run `yidam intersect check` here before anything else

With no inventory installed it evaluates every control against every fixture under
`.yidam/roles/fleet/fixtures/`, and tests that renaming ids and terms changes no answer. A
control that sorts ids, or reads the first node, fails here.

## 5. Add a fixture for the case the control is about

If no fixture has a node the control would fail, nothing exercises its failure. `orphan` is
there for `single-owner`.
