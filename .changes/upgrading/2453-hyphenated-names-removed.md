### The hyphenated `index-*` and `catalog-*` commands are removed

`yidam index-build`, `index-push`, `index-verify` and `index-status` are gone.
So are `catalog-audit`, `catalog-fetch`, `catalog-extract` and `catalog-profile`.
They ran as hidden aliases for one release, and now clap refuses them as unknown commands.
Use `yidam index build`, `index push`, `index verify` and `index status`.
Use `yidam catalog audit`, `catalog fetch`, `catalog extract` and `catalog profile`.
Move any CI step, mise task or script that still spells the hyphenated name.
REGEN block names and the built-in cluster step names keep their hyphens.
The MCP contract is 0.61.0, because the `retrieve` notes now spell the new commands.
