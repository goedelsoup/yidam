### The Antigravity plugin now installs from the latest CLI release

**The README clones the `plugin-release` branch (#2733).** It holds the plugin that the latest CLI
release shipped. If you installed from an earlier clone, run these in it:

```bash
git fetch origin
```

```bash
git switch plugin-release
```

Then install the plugin again, as
[the plugin README](https://github.com/goedelsoup/yidam/blob/main/yidam/plugin/README.md#antigravity)
says.
