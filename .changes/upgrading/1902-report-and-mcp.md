### The graph report and licensed_edges show the declarations

**`yidam graph --format json` carries a class's metrics and an edge's bound (#1902, #1903).**
Each class may gain `classes[].metrics`, and each edge `classes[].edges[].cardinality`.
A metric is listed when it has a name, even one `lint` reports.
It carries the `unit` of the property it is taken `over`, except on a `count`.
A class that declares neither emits exactly what it emitted before.

The MCP tool `licensed_edges` gives each edge its `cardinality` when it declares one.
An edge without one has no `cardinality` key, rather than a null.
The MCP contract moves from 0.42.0 to 0.43.0.
