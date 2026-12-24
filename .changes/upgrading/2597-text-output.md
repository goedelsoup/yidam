### Text output may change in any release

**The CLI reference no longer calls `text` output byte-stable.** Text is for a person and may change
in any release. A script should read `--format json`, which is the contract.

One line is excepted. The first line of `yidam --version` keeps its form.
