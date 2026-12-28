### More files say when a corpus is too new for the binary

**An unknown key now names its cause in every strict file, where the pin explains it (#2749).** An
older binary already said so for the config, the dependency manifest, roles and bindings. It now
does for these too:

- `.yidam/capabilities.toml`, a gather, and a seat's dispatch declaration.
- `.yidam/authorship.yml`, a warehouse feed, and `.yidam/corpus/corpus.toml`.
- `interval:` in a class file, and `refusals:` in `universal.yml`.
- A source pack, `routes.yml`, and the `policy:` of a kuten profile.
- The file `yidam serve --oauth` names.

The line names the release to install, and the key follows it. Nothing that was accepted is now
refused, and no exit code moves. In `yidam lint`, `yidam graph-check` and `yidam source check` the
line is part of the finding.

**A role refused in an installed dependency opens with a new line.** The installed copy does not
record its release, so the line says that this binary cannot tell. Update the dependency or the
binary. A script that matched the first line of that error needs the new one.

A pin that is absent, `unreleased`, or no newer than the binary changes nothing else. See
[Versioning](versioning.md#how-a-derived-repo-adopts-a-newer-one).
