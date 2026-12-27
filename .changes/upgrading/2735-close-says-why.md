### A `close:` says when the baseline forgave the finding

**Nothing to do (#2735).** `yidam propose` closes a node's question once its finding stops failing the
gate, and blessing the finding does that. The commit said that the finding `is gone`, while `yidam lint`
still reported it.

The commit now says which of these happened. When it closes a question has not changed.

- The finding is gone.
- The baseline now forgives it.
- It is no longer an error.
- `lint` reports the check there only in other words. That may be the same finding changed, or another.

A script that matches the subject of a `close:` commit will see three new wordings:

- `the baseline now forgives this [<check>] finding`
- `this [<check>] finding no longer fails the gate`
- `lint no longer reports this [<check>] finding in these words`
