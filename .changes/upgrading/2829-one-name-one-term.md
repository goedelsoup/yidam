### A binding must bind one of a class and a relationship that share a name

**`yidam intersect` refuses a binding that binds neither (#2829).** A gap names the class or the
relationship by its name alone. With both unbound, `intersect run` printed the same gap twice. The
command now stops with an error. The error names the role's corpus, its file and the name.

Only that case is refused. A binding that binds the class, the relationship or both works as before.
Where it binds one, the text of `run`, `check`, `collate` and `diff` now says which is unbound:
`relationship owner`, not `owner`. The JSON is the same.

**What to do.** Look for a name that is under both `[classes]` and `[relationships]` in a
`role.toml`. If a binding of that role maps neither, do one of these:

- Bind the class or the relationship.
- Rename one of them in the role. Then change its fixtures, its rules, each norm's `selects` and
  each binding to match.

If the role is another repository's, you cannot rename it. Bind one of the two. If your corpus has
nothing to bind, stay on the yidam you have until that repository renames it. Then move your pin to
the renamed role and upgrade.

In a collation, a seat that binds neither is withheld, and the other seats are read.

`intersect diff` reads the binding at both commits, and refuses a range where either binds neither.
It also carried one gap where the class was unbound at one commit and the relationship at the other.
It now lists one gap closed and one opened.
