### An agent's commit names the model that wrote it

**Nothing to run (#2924).** The vendored conduct guideline has one new rule. A commit an agent
writes names its model in a `Co-Authored-By:` trailer. An amend or a squash keeps the line.

**What the line is worth.** It records and grants nothing. A missing line means unknown, so your
older commits need no change. No check reads it.

**What your harness does.** Claude Code adds the line by default, and its `attribution` setting can
turn it off. Codex does not name the model by default. What Antigravity writes has not been
checked. [The plugin's README](../yidam/plugin/README.md) says more about both. The scaffold sets nothing.
