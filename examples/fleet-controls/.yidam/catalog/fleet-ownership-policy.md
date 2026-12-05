---
name: fleet-ownership-policy
description: An organization's internal policy on who answers for the infrastructure it runs, and the review that commissioning dates trigger.
type: document
obtained: true
location:
  - kind: address
    value: The organization's policy register, section "Infrastructure ownership"
    description: |
      An internal policy document, read in full. It is written for people, so every control
      here is one sentence of it restated as something a query can check.
---

# Fleet ownership policy

The policy says three things about the infrastructure an organization runs, and the three
controls in this corpus are those three sentences:

- Everything the organization runs has exactly one owner, and the owner can be named outside
  the team that operates it.
- Anything that entered service before the review date is reviewed.
- The review reports, for each owner, how much they answer for.

It never names a cloud, a machine or a network. It says *asset* and *owner*, and it leaves
what counts as an asset to whoever applies it. That is the property this corpus keeps: the
controls are written in the policy's words, in the `fleet` role, and an inventory says how its
own classes fill that role in a binding it authors.

## What this corpus takes from it

The **wording** of the three rules, and the **review date**, 2025-06-01. The policy itself is
**illustrative**: no organization's register is quoted, and the date is a placeholder of the
right shape.

## What it does not answer

**It does not say what an asset is.** A machine is plainly one. A network is one to a reader
who thinks of it as something run, and is not to one who thinks of it as something machines
run *on*. The policy is silent, so the binding decides, and a different inventory may decide
differently without either being wrong.

**It does not say what an owner is held to.** "Answers for" has no ceiling and no service
level. `holdings` therefore reports a count and passes no verdict.

**It does not say whether a retired asset is still in the fleet.** See
`objective/accountability`, where that is recorded as open.
