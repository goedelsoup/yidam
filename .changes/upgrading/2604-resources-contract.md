### The MCP contract now covers resource URIs and the shape of a prompt

**The MCP contract is now 0.66.0, and `tools.json` has a `resources` section (#2604).** It lists the
five `resources/*` and `prompts/*` methods, the `yidam://` URI templates, and a prompt's fields.
Changing a template now moves the contract version.

**A prompt's name is not covered, and never will be.** Each corpus serves its own skills as prompts,
and its own skill replaces a plugin skill of the same name.

**What to do.** Nothing, unless your client has a prompt name written into it. Read the names from
`prompts/list` instead. No URI, method or prompt changed in this release.
