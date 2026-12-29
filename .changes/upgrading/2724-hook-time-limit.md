### A session hook stops reading after 20 seconds, and says what it did not read

**This affects a corpus whose `yidam hook stop` or `session-start` is slow (#2724).** The scaffold
gives each hook 30 seconds. A hook that ran past it was killed. The turn waited all that time, and
its round was lost.

Both hooks now stop reading after 20 seconds. They record the round with what they have, and name
each part they did not read:

```text
yidam: not read: the due clocks (still being read after 20 s); the manifest's steps (not started after 20 s) — `yidam cycle --record` reads every part, with no limit
```

Such a part is not a clean one. The round record lists it under `unread`, beside what the last round
to read it saw. The next full round is compared with that. `yidam doctor` warns while the last
round is partial.

**What to do.** Nothing, or run `yidam cycle --record` when you see the message. The 20 seconds do
not follow the `timeout` in your own settings. If you raised that for a slow hook, it
still stops at 20.
