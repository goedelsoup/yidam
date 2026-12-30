# Committed results

Each directory here is one captured bootstrap run. [HARNESS.md](../HARNESS.md#the-committed-baseline)
says what a baseline is and how the harness tests read it.

## What each run was given

| Run | Worktree |
|---|---|
| `causal-inference/claude-sonnet-4-6/2026-08-21` | Every tracked file except `yidam/tests/` |

A run made after #3031 is given what `yidam clone` copies, less `yidam/tests/`. It has no `docs/`,
no `examples/` and no `.github/`.

The run of 2026-08-21 had all three. `docs/quality-rubric.md` is a copy of the rubric, so that
agent could read the criteria it was scored by. Do not read a difference between that run and a
later one as a change in the model. `harness diff` does not refuse the pair, because both are at
the same protocol version.

A new baseline needs a paid run. Add a row here when one is recorded.
