### An edge target that is not a string is an error

**`yidam lint` gains `edge-target-not-a-string`, an error that gates (#2102).**
It reports a class file whose edge writes `target:` as a number, a boolean, a list or a mapping.
Such a value names no class.
The CLI gate read it as a class spelled that way, and the SDKs read it as any class.

A corpus that declares one now fails `yidam lint`.
Write the class's name, in quotes if it is spelled like a number or a boolean.
An edge with no `target:` is not reported.
