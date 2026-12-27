### A bundle built over uncommitted edits says so

**`yidam bundle` warns where the commit it names does not hold what it packs (#2853).** The bundle's
`manifest.yml` gains `uncommitted: true`, and the warning names the files. The files compared are the
classes, instances, skills, decisions and roles. An untracked, ignored or removed file counts,
though not an ignored file inside a submodule.
`yidam export` does the same for its `bundle` and `web` formats. `yidam tonpa` warns when it installs
such a bundle, and `yidam serve --bundle` when it serves one. See
[what the field does not see](sharing-derivations.md#what-a-bundle-is).

A bundle of a clean tree does not have the field, and is what it was. `bundle_version` stays `"1"`.
An older `yidam` installs a bundle with the field and says nothing about it.

**What to do.** Nothing, unless you see the warning. Then commit the files and build again. The exit
codes are what they were.
