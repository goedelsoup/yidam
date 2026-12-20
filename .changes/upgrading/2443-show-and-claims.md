### `yidam show` and `yidam claims` read one node from a shell

**Two commands answer what an agent read with `cat` (#2443).**
`yidam show <class>/<slug>` prints one node, as the MCP `get_node` tool answers it.
`--select` narrows it to the fields you name, such as `links`, `properties.<name>` or `body`.
`yidam claims` lists claims and their standing, as the MCP `claims` tool does.
It takes `--node`, `--standing`, `--class` and `--k`. See [the CLI reference](cli-reference.md).

A new repository's `AGENTS.md` now names both as the way to read a node.
`init` never rewrites an `AGENTS.md` that is already there.
To give your agents the same guidance, add this paragraph to yours:

```markdown
To read a node, use the command line rather than the file. `yidam show <class>/<slug>`
prints its label, description and links, and `--select` narrows it to the
fields you name, such as `properties.<name>` or `body`. `yidam claims --node
<class>/<slug>` lists what it asserts and at which standing. Open the YAML
to edit it.
```
