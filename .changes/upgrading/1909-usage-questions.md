### `propose` can ask about a gap callers keep hitting

**A new key, `[propose] open_gap_after`, licenses it (#1909).** It is a number of recorded calls.
Past it, `yidam propose` drafts an `open:` question for a class with no instance, or a relationship
no instance authors. The question goes in the class file, marked as raised from usage.

Unset, nothing is drafted. To use it, set `[serve] record` and run `yidam record --fold`, since only
the committed counts are read. [The reference](cli-reference.md#a-question-raised-from-usage) says
what is skipped and how to decline one.

In `propose` JSON, `open_gap_after` is new. The MCP tool's answer has no new field.
An older binary refuses a configuration key it does not know. Upgrade every reader before you set it.
