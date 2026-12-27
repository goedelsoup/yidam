### A release of a bundle declared private stops before it is built

**A release that worked may now refuse (#2720).** This is for a corpus that has `.yidam/publishable`
and names `.yidam/bundle.yiz` in `.yidam/private-paths`. The release did not count that line, so
it built the bundle and published it.

`yidam policy gate disclose/derived --kind bundle` now refuses for that line whether or not the file
is there, and exits 1. `yidam vault push --bundle` does too. Any other declared path still counts
only where it holds something.

**What to do.** To publish the bundle, take the line out of `.yidam/private-paths`. To keep it
private, remove `.yidam/publishable`, and check whether an earlier release carries the file.

A rule of your own in `.yidam/policy/disclose/derived.rego` still decides. Its input now names
`.yidam/bundle.yiz` among the bundle's sources, and says the path holds nothing until a bundle is
built. A copy of our older rule therefore accepts it at the guard, before the build. It refuses once
the file is there, if your `release.yml` asks the gate again after the build.
