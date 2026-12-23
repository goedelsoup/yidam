### A seat you run yourself says what its `Config` hash covers

**`electors.md` gains an optional `Covers` column (#2610).** It says in words what the seat's
`Config` hash covers, such as *the system prompt and the tool list*. A seat that `yidam dispatch`
runs leaves it blank. Its declaration already fixes what the hash covers.

**An agent seat you run yourself now reads as `unrecorded` until it fills in `Covers`.** Before,
two such seats with different hashes read as `distinct-seats`. Two people can hash one setup
differently, so that answer was not safe. Nothing changes for these seats:

- a human seat
- a seat whose branch carries `.yidam/sangha/dispatch/<name>.toml` at the tip that was read
- seats with the same `Model`, `Version` and `Config`, which still read as `shared-configuration`
- a seat that leaves `Model`, `Version` or `Config` blank, which was already `unrecorded`

**A settled resolution can gain a finding.** `resolution-independence-mismatch` reports one that
states `distinct-seats` over such a seat. The finding is Info, so it does not gate. The registry is
read at the tips the record names, so adding `Covers` today does not clear it. Change the
record's `independence:` to `unrecorded`, or leave the finding. A record that states no value is no
longer asked to write `distinct-seats` over such a seat.

**To adopt it,** add the column to your registry after `Config`, and fill it in on each seat's own
branch. Columns are found by their header, so a registry without it still parses. An older `yidam`
ignores the column. If your registry already has a `Covers` column of its own, rename that one.

**`PROTOCOL.md` answers two more questions (#2608, #2609).** Your copy was installed once, so add
these by hand. The first goes at the end of step 4, and the second under "What binds, and what does
not":

```markdown
   **Where the positions together entail an important claim that none of them states, you may open
   a `ma/*` position carrying it**, as `[inference]`, for a later resolution to settle. This is
   permitted, not required: recording it as an open question under `What remains open` is enough.
```

```markdown
- **A later conflict with an abstainer's un-adopted position is an ordinary tension.** When a later
  resolution reads that position, the conflict becomes an open-question node or a new synthesis
  like any other.
```
