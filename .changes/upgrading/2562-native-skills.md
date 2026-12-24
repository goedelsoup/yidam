### A corpus's built skills can appear in Codex's own skill list

**This is off until you ask for it, and nothing changes for you until then (#2562).** Codex and
Antigravity list skills from `.agents/skills/`. A skill in `.yidam/skills/` was only an MCP prompt.

To turn it on, run both commands and commit what they write:

```bash
yidam migrate scaffold --entry native-skills
```

```bash
yidam regen native-skills
```

Each skill with `status: built` gets a small `SKILL.md` that points at your file. Keep editing the
file in `.yidam/skills/`. `yidam regen` updates, renames and removes the entries.

A skill you already keep in `.agents/skills/` is never overwritten. If one has the same name, the
table in `.agents/skills/README.md` says `conflict`, and you rename one of the two.

**Update every clone's `yidam` first.** An older one does not know the block, and its
`yidam regen --check` fails on it. That includes the version your CI installs.

[Built skills in an agent's own list](cli-reference.md#built-skills-in-an-agents-own-list) covers
adding, replacing and turning off.
