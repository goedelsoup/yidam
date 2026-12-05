### A Rego rule that runs past five seconds now fails

**The policy engine's five-second evaluation limit is now enforced (#2119).**
Before this release, the build read no clock, so the limit stopped nothing.
A rule that looped or ran long was waited on until it finished.

**What changes for you: nothing, unless one of your rules takes longer than five seconds.**
That rule now fails with a time-limit error in `lint`, `policy test` and every other reader.
The repair is to make the rule cheaper, usually by narrowing a comprehension over `input`.
