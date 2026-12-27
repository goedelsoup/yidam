# samudaya

*Arising.* The conditions that give rise to a specific bootstrap.

`samudaya/` is a transient influence layer placed in a repository before the bootstrap agent
arrives. It shapes what the bootstrap produces — then is consumed and destroyed as part of
the genesis event. If samudaya/ survives genesis, something went wrong.

## Purpose

An yidam-derived repository can be bootstrapped from nothing, using only the generic
ontology-discovery dialogue. But when a domain has prior commitments — known concepts,
required relationships, or constraints on scope — samudaya lets you express them before the
agent begins. The bootstrap reads samudaya/, folds its commitments into the dialogue, and
scaffolds accordingly.

Samudaya seeds the ontology-discovery loop. It does not replace it.

## Contents

Each file in `samudaya/` is a markdown document with YAML frontmatter declaring its role:

```yaml
---
kind: axiom | hint | constraint | augmentation
constitutional: true | false   # augmentations only
---
```

**`axiom`** — A concept that must appear in the corpus. The bootstrap will ensure a node
exists for it. Body: name and a one-sentence framing of why it is irreducible to this domain.

**`hint`** — A suggested relationship or direction for the ontology. The bootstrap will
surface it during discovery but may discard it if the user's answers do not support it.

**`constraint`** — A scope boundary or structural restriction. Examples: "do not scaffold
`web/`", "the domain is restricted to offline inference settings".

**`augmentation`** — Additional prelude content: guidelines, conduct norms, or constitutional
extensions that apply to this derived repo. Treated as if part of the prelude during the
bootstrap run. Constitutional augmentations (`constitutional: true`; extensions to
[CONSTITUTION.md](../yidam/prelude/CONSTITUTION.md)) are sealed into the derived repo's
`.yidam/constitution/` by the genesis commit — they become domain-specific articles that govern
that repo's sangha resolutions for its lifetime. Put the article's rule beside it as
`<stem>.rego`, with its cases in `<stem>_test.rego`, and `yidam lint` checks the repository
against it. Non-constitutional augmentations (`constitutional: false`; guidelines,
conduct norms) do not persist once samudaya is consumed.

`yidam samudaya-audit` validates all of this — unknown kinds, missing titles, augmentations
without the `constitutional:` flag — and prints a `[review]` line for each constitutional
augmentation so it can be checked against the constitution before genesis. It exits 1 on any
problem. An article with no rule beside it is a note, not a problem.

## Examples

[`examples/`](examples/README.md) holds one stub per `kind`, showing the format, and complete
seed sets for five domains — genealogy, museum provenance, language documentation, curriculum map, assurance case — showing
what a seed set actually says. Nothing there is a seed of *this* repository: both consumers
skip `examples/`, so the sets are inert here and a derived repository inherits none of them.

## Lifecycle

1. Author places `samudaya/` files in the repository and runs `yidam samudaya-audit` to
   validate them, before invoking the bootstrap agent. (The bootstrap also runs the audit
   itself when a binary is present, but the author's machine is where one usually is.)
2. Bootstrap reads samudaya/ before beginning the ontology-discovery dialogue.
3. Bootstrap folds axioms and hints into the discovery loop; enforces constraints during
   scaffolding; treats augmentations as additional prelude.
4. After the genesis commit, the bootstrap commits the removal of `samudaya/` as an explicit
   consumption event. The commit message records what was consumed and what it influenced.
5. `samudaya/` no longer exists in the working tree. Its content is preserved in git history
   as provenance for the genesis ontology.

## What samudaya is not

- A replacement for dialogue: the bootstrap must still ask and confirm with the user
- A schema or config file: it is consumed by an agent, not a program — `yidam samudaya-audit`
  parses the frontmatter to validate it, but the bodies are prose for the bootstrap dialogue,
  not fields
- A persistent part of the repo: presence after genesis is an error state
