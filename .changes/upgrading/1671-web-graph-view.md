### The web export gains a graph view

**`yidam export --format web` now draws the whole corpus as a graph (#1671).**

A `graph` tab sits beside search on the exported page.
It draws every node and link the bundle already carries.
Two filters narrow it, by class and by standing.
A node's links hide with it, and a node left without links is drawn as isolated.
Selecting a node, by click or from the keyboard, opens its detail view.
The bundle format is unchanged, and the page makes no new request.
Re-export to get the new page.
