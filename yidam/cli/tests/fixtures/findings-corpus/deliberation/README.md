A lint positive-case fixture for `yidam/cli/tests/suite/findings_corpus.rs`. It is broken on purpose and is never an example to copy.

## How it is staged

The usual recipe, plus three things:

- `later/` is held out of the first two commits. Its tree is laid over the root in a third commit, `establish: the later reads`.
- `branches.txt` lines read `<branch> <subject|HEAD>`. After every commit, each branch is created at the newest commit with that subject.
- Each `subjects.txt` line is expanded with `printf '%b'`, so a `\n` writes a message body.

Each broken file below is broken for one reason.

| File | Check |
| --- | --- |
| `.yidam/sangha/resolutions/resolution-annotation-malformed.md` | `resolution-annotation-malformed` |
| `.yidam/sangha/resolutions/resolution-annotation-decides.md` | `resolution-annotation-decides` |
| `.yidam/sangha/resolutions/resolution-elector-unregistered.md` | `resolution-elector-unregistered` |
| `.yidam/sangha/resolutions/resolution-executor-unrecorded.md` | `resolution-executor-unrecorded` |
| `.yidam/sangha/resolutions/resolution-deliberation-unrecorded.md` | `resolution-deliberation-unrecorded` |
| `.yidam/sangha/resolutions/resolution-independence-mismatch.md` | `resolution-independence-mismatch` |
| `.yidam/sangha/resolutions/resolution-scope-unverifiable.md` | `resolution-scope-unverifiable` |
| `later/.yidam/sangha/resolutions/resolution-scope-unheld.md` and `later/.yidam/corpus/concept/seated.yml` | `resolution-scope-unheld` |
| `.yidam/runs/elector/cartographer.yml` | `elector-receipt-disagrees` |
| The `fingerprinted` row of `.yidam/sangha/electors.md` | `elector-signature-unverified` |
| `ma/abstainer` and the `adopt:` line of `subjects.txt` | `elector-baseline-unmet` |
| `ma/absentee` in `branches.txt` | `elector-baseline-undeclared` |
| `ma/abstainer` in `branches.txt` | `elector-holds-unadopted` |
| `ma/absentee` and `.yidam/sangha/positions/absentee-depth.md` | `elector-commitments-absent` |
| `.yidam/sangha/commitments/misfiler.md` | `elector-commitments-malformed` |
| `.yidam/sangha/positions/forgetter-depth.md` | `elector-position-unindexed` |
| `.yidam/sangha/commitments/vanisher.md`, then `later/.yidam/sangha/commitments/vanisher.md` | `elector-commitment-vanished` |
| `.yidam/constitution/violated.rego` | `domain-article-violated` |
| `later/.yidam/constitution/added-after-genesis.md` | `domain-article-edited` |
| `.yidam/constitution/unproven.rego` | `domain-article-unproven` |
| The `tinker:` line of `subjects.txt` | `unrecognized-verb` |

No row is given for `domain-article-unverifiable`. It fires only in a shallow clone, or where no genesis commit can be read, and the recipe always makes a full history.

## Unavoidable incidental findings

- `elector-baseline-undeclared` fires on `ma/forgetter`, `ma/misfiler` and `ma/vanisher` too. Only `ma/abstainer` carries a `Baseline:` line.
- `elector-holds-unadopted` fires on `ma/vanisher` too. That branch has to reach the later commit to see its commitments change, and that commit is also where records settle.

The `Key` cell of `fingerprinted` holds a made-up `SHA256:` fingerprint. It is not key material.
