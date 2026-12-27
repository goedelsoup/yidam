### Dependencies are not installed through a symbolic link

**An install refuses a `.yidam/tonpa` that is a symbolic link.** So it does where `.yidam` is one, or
the folder of the dependency, `.yidam/tonpa/<name>`. For a name such as `org/up`, `.yidam/tonpa/org` is
held to this too. So is tonpa's own `.yidam/tonpa/.swap`.
Before, such a link was accepted.

`yidam tonpa add`, `yidam tonpa install` and `yidam tonpa update` name the link and exit 2. So does a
`yidam cluster step` over an intersection, before it fetches the dependency. That step also refuses a
link inside a copy that the corpus commits.
A `path` dependency with no `rev` is not installed, so it is not affected.

**`yidam cluster ask` refuses a peer that is not a dependency name.** A name is one or more plain path
segments, as `yidam tonpa add` already requires. The peer's record says `refused`, with the reason.

**What to do.** Remove the link that is named and make a real directory there. Commit
`.yidam/tonpa/tonpa.lock` in it, then run `yidam tonpa install`. A corpus with no such link is not
affected.
