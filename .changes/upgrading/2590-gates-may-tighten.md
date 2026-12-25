### A minor release may add a check that fails, and says so here

**Nothing fails that did not before (#2590).** This is the rule for later releases. A minor release may
add a check at error severity, or raise a severity. A patch release does neither. Your CI runs the
release you pin, so you meet a new check when you move the pin.

Each such check is named in an upgrade note. No config key holds one at warning.

A set of values in a JSON report may also grow in a minor release. A script that reads one should
treat a value it does not know as unknown. It should not fail on it. The table is in
[versioning](versioning.md#a-gate-may-get-stricter-in-a-minor-release).
