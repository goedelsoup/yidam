### `serve --http` starts where the pin is shadowed and nobody reads its stderr

**A shadowed pin no longer keeps `yidam serve --http` from starting (#2859).** Where a repository
pins a binary and another one answers, `yidam` warns on stderr before it runs the command. That
warning now goes through the queue `serve --http` has for its other lines.

| Its stderr | Before | Now |
|---|---|---|
| A pipe that is already full | The server never started | It starts, within about 2 seconds |
| Closed | The server exited 101 | It starts, and the warning is lost |

Every other command still waits for a full stderr to be read before it goes on.

**What to do.** Nothing.
