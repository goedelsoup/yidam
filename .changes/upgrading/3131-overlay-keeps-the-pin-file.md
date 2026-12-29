### `yidam overlay` refuses a `.yidam.toml` you have edited

**Check a project you overlaid more than once before its bootstrap (#3131).** `yidam overlay`
wrote `.yidam.toml` over whatever the target had, and exited 0. A `[build]` table or a comment you
had added was lost.

The command now refuses such a target before it copies anything. It still replaces a
`.yidam.toml` that yidam wrote and nobody has edited, so an overlay can be run twice.

**What to do.**

- If you had committed the file, `git log -p -- .yidam.toml` shows a table an earlier overlay
  dropped. Put it back by hand.
- If the command refuses, move `.yidam.toml` aside and run it again. Then add your own tables to
  the new file.
- A pin written by another yidam release can differ in its comment, and is refused too. The same
  steps apply.
