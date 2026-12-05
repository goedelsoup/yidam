### A calculator is handed only the environment it declares

**A step or elector now starts from a cleared environment plus a short base list (#2245).**
Before this release, a calculator saw every variable in the caller's shell except credentials.
What it computed could depend on who ran `yidam run`.

**What changes for you: nothing, unless a calculator or elector read a variable of its own.**
`yidam run`, `cluster` and `dispatch` now hand on only `PATH`, `HOME`, `TMPDIR`, `LANG`, `LC_*`, `TZ` and `TERM`.
The step contract variables are set as before.
A tool found through mise shims may need `MISE_*` variables, which are no longer passed.
The repair is to name each variable the step needs in its declaration.
Add `pass_env = ["AWS_PROFILE"]` to the capability in `.yidam/capabilities.toml`.
An elector declares `pass_env` in `.yidam/sangha/dispatch/<name>.toml`, and it changes the seat's `Config` hash.
A credential named in `pass_env` is handed on, because the committed declaration is your consent.
An older `yidam` refuses a manifest that declares `pass_env`, so upgrade every runner first.
