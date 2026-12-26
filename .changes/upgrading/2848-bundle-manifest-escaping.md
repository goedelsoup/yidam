### `yidam bundle` escapes what it writes in `manifest.yml`

**A bundle whose genesis subject holds a `"` or a `\` now has a manifest that parses (#2848).**
Before, `yidam bundle` wrote the subject as it was. `yidam tonpa add` then pinned the bundle without
its commit, genesis or index model. The other string fields are escaped the same way. So are
tabs, line breaks, other control characters and a few Unicode separators. A manifest whose strings
hold none of these keeps its bytes.

**What to do.** If your genesis subject holds a `"` or a `\`, publish the bundle again with this
release. Each consumer then runs `yidam tonpa update <name>`. Nobody else has anything to do.

`yidam doctor` gave `mise run tonpa-install` as the remedy for such a bundle, which changed nothing.
It now names `yidam tonpa update` and says when the producer has to build the bundle again.
