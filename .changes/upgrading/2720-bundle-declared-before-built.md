### A release of a bundle declared private stops before it is built

**A release that worked may now refuse (#2720).** This is for a corpus that has `.yidam/publishable`
and names `.yidam/bundle.yiz` in `.yidam/private-paths`. The line counted only where the file was
there, and a release asks before it builds one. So the release built the bundle and published it.

`yidam policy gate disclose/derived --kind bundle` now refuses for that line whether or not the file
is there, and exits 1. `yidam vault push --bundle` does too. Any other declared path still counts
only where it holds something.

**What to do.** To publish the bundle, take the line out of `.yidam/private-paths`. To keep it
private, remove `.yidam/publishable`, and check whether an earlier release carries the file.

A rule of your own in `.yidam/policy/disclose/derived.rego` still decides. It is given what it was
given before, so it accepts such a release until you change it.
