### A node below its class directory is named by its whole path

**A node file nested below its class directory now has its whole path as its id (#1637).**

Only a corpus with a node file below its class directory is affected.
A node directly under its class directory keeps its `<class>/<name>` id.
Before, `.yidam/corpus/a/b/x.yml` was named `b/x`, and so was `.yidam/corpus/c/b/x.yml`.
Now they are `a/b/x` and `c/b/x`.
`yidam export` in GraphML, llms and RDF, `yidam bundle`, `record`, the warehouse and MCP `list_nodes` use the new id.
A dependency read from a bundle names its nested nodes the same way.
A bundle now carries each nested node at its own path, so the two `x` files no longer collide.
A link in a nested node resolves from the directory holding its file.
A node's class is the first directory under the corpus, as #1958 describes.
`yidam record` no longer matches a recorded call that named a nested node by the old `b/x` form.
