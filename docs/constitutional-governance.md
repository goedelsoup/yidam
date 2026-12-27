# Constitutional governance

The constitution is invariant across all derived repos. It cannot be overridden by resolution.

[See Article V in practice](when-agents-disagree.md) when a resolution introduces an open question.

**Article I — Primacy of the Prelude**: The prelude cannot be overridden by resolution.

**Article II — Epistemic Equality**: No elector's position is privileged by identity, seniority, or model. Human and agent electors are equal.

**Article III — Provenance**: Resolution must preserve ancestry. Unresolved tensions become open-question nodes. `ma/*` branches are never rewritten after resolution.

**Article IV — Legibility**: A resolution that cannot be described legibly must not proceed.

**Article V — Scope Fidelity**: Resolution may only synthesize knowledge present in the participating positions. It may not introduce new claims.

**Article VI — Minimal Authority**: The sangha exercises the minimum authority needed for coherence. Positions that do not conflict are inherited as-is.

## Domain articles

A repository may add articles of its own at genesis. Each is prose in `.yidam/constitution/`, with an optional Rego rule beside it. `yidam lint` evaluates the rule as the genesis commit holds it.

A rule reads the sangha report and every corpus node's file, class, properties and links. [RFC-0047](rfcs/0047-sealed-domain-articles.md) gives the exact shape.
