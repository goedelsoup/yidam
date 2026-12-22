### `due` gains a tenth clock, for an ontology nobody has reviewed

**`yidam due` now reads an `ontology` clock, declared as `[due] ontology_after` (#2132, RFC-0093).**
It counts the corpus commits since the last recorded review of the ontology.
A decision record marked `reviews: ontology` is that review, whether or not a class changed.
Editing a class file does not discharge the clock.
[`ontology_after`](configuration.md#due-ontology_after) has the rules.

**What changes for you: one more row, and nothing is owed until you declare the key.**
The new row reads `undeclared`, and `due` counts one more clock with no interval.
A consumer that counted the clocks in `due` or `cycle` JSON now sees ten.
`yidam cluster admit` never admits a run on this clock, because no run reviews an ontology.

**Declare the key only once every reader has this release.**
An older binary refuses a `config.toml` that holds a key it does not know.
