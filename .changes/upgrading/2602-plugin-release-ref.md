### The Claude Code plugin now comes from the latest CLI release

**The marketplace entry no longer installs from the default branch (#2602).** It installs from the
commit of the latest `cli/v*` release. The skills then describe a binary you can download.

You do not add the marketplace again. Refresh it, then update the plugin:

```bash
claude plugin marketplace update yidam
```

```bash
claude plugin update yidam@yidam
```

Auto-update is off by default for this marketplace, so nothing changes until you do.

If a skill names a tool or flag your binary lacks, upgrade `yidam`. The Codex and Antigravity
installs are unchanged, and still come from the default branch.
