### A template read cut off at its deadline leaves nothing running

**The `template` clock now ends git's helpers as well as git (#2646).** Before, only
`git ls-remote` was killed. Its helper `git-remote-http` kept reading for as long as the origin kept
sending. A hook could leave one behind each day.

The deadlines are the same: two seconds in a hook, and twenty for `yidam due` and `yidam cycle`.
Ctrl-C and an ssh wrapper that asks for a passphrase work as before. Do nothing.

A connection that ssh keeps open by itself, with `ControlPersist`, is left alone. On Windows, which
no release targets, only git is ended.
