### MCP refusals of an argument or a node id say how to recover

Every argument refusal now begins `invalid-argument:`, where it began `invalid argument:`.
A missing argument reads `invalid-argument: id is required`.
An undeclared argument also lists the arguments the tool takes.

`get_node` and `neighbors` refuse an unknown id with text beginning `unknown-node:`.
It began `node not found:`.
The refusal names every id one edit from the one written.
A bare name, such as `traversal`, is answered with the ids that carry it.
`paths` and `yidam query --paths` add the same hint to their `unknown-node` rejection.

A client matching on the old prefixes must match the new ones.
A string of digits is still refused where an integer is declared.
The MCP contract is 0.54.0.
