### `yidam migrate` escapes a value it writes

**`yidam migrate value` to a value holding a `\` now leaves files that parse (#2870).** Before, it
wrote the value inside double quotes as it was. The class file and the drafted decision record then
did not parse. Or `\t` read back as a tab, and nothing said so. A line break, a tab and any other
control character are escaped too. A value a YAML 1.1 reader takes for a boolean, such as `yes`, is
now quoted.

**What to do.** Nothing, unless you ran `migrate value` to a value holding a `\`. `yidam lint` names a
file that does not parse. For the other case, read the `values:` list and correct it by hand.
