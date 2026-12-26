### A `close:` says when the baseline forgave the finding

**Nothing to do (#2735).** `yidam propose` closes a node's question once its finding stops failing the
gate, and blessing the finding does that. The commit said that the finding `is gone`, while `yidam lint`
still reported it.

The commit now says which of three things happened. The finding is gone, the baseline now forgives it,
or it is no longer an error. When it closes a question has not changed.

A script that matches the subject of a `close:` commit will see two new wordings:
`the baseline now forgives this [<check>] finding` and `this [<check>] finding no longer fails the gate`.
