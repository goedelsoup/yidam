### A role may not give a class and a relationship one name

**`yidam intersect` refuses a role that does (#2829).** A gap names the class or the relationship by
its name alone. With both unbound, `intersect run` printed the same gap twice. `intersect diff` kept
one row for the two. When a commit bound one of them, `diff` showed no change.

Every `intersect` command that reads the role now stops with an error. The error names the file and
the name. This includes a role whose class and relationship are both bound, which worked before.

**What to do.** Look for a name that is under both `[classes]` and `[relationships]` in a
`role.toml`. Rename one of them there. Then make the same change in:

- the role's fixtures
- each norm's `selects`
- the role's `.rego` and `.glu` files
- each binding or collation that maps it

If the role is another repository's, you cannot rename it. Stay on the yidam you have until that
repository renames it. Then move your pin to the renamed role, change your binding and upgrade.

No other role has anything to do.

`intersect diff` reads the role at both commits. It refuses a range where either commit pins a role
with the shared name. Diff from the commit that renamed it.
