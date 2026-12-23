### The VS Code extension offers quick fixes

**The extension now offers the repairs `yidam lint --fix` makes (#2539).** It offers them one finding at
a time, with the titles the language server uses. VS Code applies the edit, and you save the file.

You need an extension release later than 0.4.0, and `yidam` 0.35.0 or later. With an older `yidam`, the
extension offers nothing and reports no error.

If a line has changed since the last lint, it is offered nothing. Save the file to lint it again.
