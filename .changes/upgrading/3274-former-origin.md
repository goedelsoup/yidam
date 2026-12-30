### A re-vendor follows yidam to its new address

yidam's repository will move from `goedelsoup/yidam` to `rigpai/yidam`. GitHub redirects the old
address, so a corpus that records it keeps working. There is nothing to do.

- **Your `origin` moves by itself.** `mise run yidam-vendor-update` rewrites it in `.yidam.toml` once
  the new address has a release. An SSH address stays SSH, and the task prints the change.
- **It takes two re-vendors.** The first brings this version of the task. The next one uses it.
- **A fork, or a mirror on another host, is left alone.**
- **`yidam cohort` and `yidam phase settle` count a citation under either name.** `goedelsoup/yidam#12`
  and `rigpai/yidam#12` are the same issue.
