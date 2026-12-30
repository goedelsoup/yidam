# Research

Explore how agents find evidence and how reviewers check work that agents do on their own.

- [**Compare search strategies** Read the draft on using an ontology to narrow a search.](system/README.md)
- [**Follow a case study** See how yidam uses links to reduce the number of files an agent reads.](system/notes/yidam-case.md)
- [**Review a proposal** Examine the evidence behind an early draft of RFC-0101.](rfc-0101-review.md)
- [**Inspect the pilot** See how the study compares supervised and unattended work.](unattended-rounds/README.md)

## How much work does a search take?

The [paper outline](system/outline.md) separates the argument from the evidence still needed.
Start with [traversal cost](system/notes/traversal-cost.md) to see what the authors count.
Then compare [ontology maps](system/notes/ontology-maps.md) with a [focused scan](system/notes/focused-scan.md).

## How do reviewers check unattended work?

The pilot asks whether fewer messages come at the cost of weaker evidence.
Compare [the instructions given to the agent](unattended-rounds/PROMPT.md) with [the audit procedure](unattended-rounds/AUDIT.md).

## How do references go stale?

A corpus names its nodes and sources by path, and a rename or a merge can leave a name behind.
Read [the study of link drift](link-drift.md) for what yidam detects and repairs today.
A claim's standing can lose its ground without any name breaking.
Read [the study of standing drift](standing-drift.md) for evidence tags, commit verbs and the records that read history.

For the design decisions behind these studies, [browse the RFC index](../rfcs/README.md#index).
