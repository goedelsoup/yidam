# The bootstrap flow

Run `yidam clone ~/my-corpus` from a template checkout. Open the new repository with
an agent and describe the domain. The [quickstart](quickstart.md#4-make-your-own--the-bootstrap-dialogue)
covers the commands.

![The template supplies a new repository with optional seeds, a scaffold and guidance. You and an agent choose classes and links before genesis.](../yidam/web/docs/public/diagrams/bootstrap.png)

[Enlarge the bootstrap flow](../yidam/web/docs/public/diagrams/bootstrap.svg)

**What survives bootstrap?** Look for the choices you made in `.yidam/decisions/` and
the classes and instances in `.yidam/corpus/`. The inherited guidance lives in
`.yidam/.vendor/prelude/`. The root file `.yidam.toml` records the template revision.

Bootstrap removes `samudaya/` and `sadhana/` after using them. For example, a seed
might suggest that a gage can point to a concept. If you accept that relationship,
look for it in the gage class under `edges`. The [Low flow diagram](visual-guide.md#the-neighborhood-of-low-flow)
shows how one station uses that relationship.

## Overview

1. **Check for samudaya** — read pre-placed seed files if present
2. **Internalize the prelude** — output a single confirmation message; wait for acknowledgment
3. **Ontology discovery dialogue** — iterative Q&A to surface the domain's core concepts. Then
   one message asks the alignment, seed count, governance mode and kuten, each with a default.
   The alignment's is `none`.
4. **Scaffold the structure** — create directory layout from templates
5. **Formalize the ontology** — write `.ont.yml` class definitions; `yidam graph-check` them
   if a binary is on `PATH`
6. **Identify implied edges, connectors, calculators** — present a structured report; await approval
7. **Seed corpus objects** — create class directories, README, ACTIONS, and instance `.yml` files
8. **Wire edges and scaffold stubs** — connect approved edges; stub approved connectors/calculators;
   `yidam graph-check` and `yidam lint --warn` the corpus if a binary is on `PATH`
9. **Write genesis commit and consume transient layers** — commit, then delete samudaya/ and sadhana/
10. **Report and offer continuation** — structured handoff with next steps

## Samudaya seed kinds

Pre-placed seed files shape the bootstrap before dialogue begins:

| Kind | Behavior |
|------|----------|
| `axiom` | Concept that must appear in the corpus; treated as pre-committed |
| `hint` | Candidate relationship to surface during discovery; may be discarded |
| `constraint` | Hard scope boundary; enforced during scaffolding |
| `augmentation` | Additional prelude content; constitutional augmentations persist permanently |

## Ontology discovery sketch format

The bootstrap confirms the ontology with the user in this format before writing any files:

**Nodes**

| Node | What it is |
|------|------------|
| `name` | one-line description |

**Edges**

```
source →[relationship]→ target
```

## The kuten confirmation

The dialogue closes with the one question that is not about the domain. Everything before it
says what the repository is *about*; a [kuten](../yidam/prelude/kuten/README.md) says what its
work is **aimed at**.

The bootstrap lists `yidam/prelude/kuten/` rather than naming a profile in prose, and quotes
that profile's own `gloss:` back to the user. With one profile shipping this is a
confirmation and not a menu:

> **This corpus's practice — its kuten — is `<name>`.** <the profile's `gloss:`, verbatim.>
> It is vendored at genesis and recorded with the revision that was vendored, and it changes
> afterwards only by a `decide:` commit carrying a superseding record. Confirm it, or say
> that no profile here describes what this corpus is for — **holding no kuten is a supported
> state**, and `yidam kuten check` reports it as one and exits zero.

The answer is written to `.yidam/decisions/kuten.yml` and lands in the genesis commit with
the other decision records. Two of its fields are read by tools:

```yaml
kuten: inquiry
revision: 2
```

The revision is copied out of the profile, never typed. Every consumer reads the kuten at the
vintage the repository holds, not at upstream's current one. If a later re-vendor moves the
two apart, `yidam kuten` says so in `AGENTS.md` instead of picking one.

The profile itself needs no step of its own. The vendor step moves the whole
`yidam/prelude/` tree into `.yidam/.vendor/prelude/`. The directory the record names therefore
arrives with the rest of the prelude. By the time the gate run that follows calls
`yidam regen`, the `AGENTS.md` kuten block has a subject.

**Declining is a real answer.** A repository holding no kuten is a supported state.
`doctor`, `yidam kuten` and `kuten check` each report it deliberately, and the bootstrap
writes no record when the user does not adopt one.

## Prelude internalized checkpoint

Before questions begin, the bootstrap outputs a standalone message:

> **Prelude internalized.** Graph model: [one sentence]. Key constraints I'll honor:
> [two or three bullet points]. Directory layout: [one sentence].

## Genesis commit quality criteria

The genesis commit message must:
- Name the domain
- Describe the ontology (what the seed nodes are)
- Note at least one edge (relationship between nodes)

A boilerplate message or a list of filenames fails.

## Continuation offer

After the genesis commit, the bootstrap asks:

> **Continue?** I can enter a seed/scaffold loop — reading the corpus, identifying gaps, and
> proposing new objects, implied edges, connectors, or calculators until the corpus reaches a
> stable initial state. Reply **yes** to continue, **no** to stop here, or describe a
> specific area to focus on.
