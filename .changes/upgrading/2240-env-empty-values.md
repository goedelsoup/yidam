### A blank environment variable is unset, for every variable yidam reads

**Every variable is now read through one registry, by one rule (#2240).**
A value that is empty, or only whitespace, reads as unset.
A value is used with its surrounding whitespace removed.
`YIDAM_SERVE_TOKEN` is the one exception: an empty token still refuses to start.

**What changes for you: three variables that were read differently.**
`YIDAM_ROOT` and `FASTEMBED_CACHE_DIR` set to whitespace alone were taken as a path; both now read as unset.
`HF_HOME` set to the empty string was reported by `model` as the cache; the configured cache is reported instead.
A `YIDAM_CONTACT`, region or STS endpoint that is not UTF-8 is an error naming the variable.
It was silently ignored before.
