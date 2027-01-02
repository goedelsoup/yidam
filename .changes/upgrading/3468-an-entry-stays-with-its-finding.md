### A baseline entry stays with its finding when the words change at the end

Some findings end with words that can change. A `dangling-edge` finding, for one, now ends with the place a
renamed node went to. Where a node had two findings of one check, the older entry could go to the wrong one.
`yidam lint` then named an accepted finding as new.

`yidam lint`, `yidam lint --bless` and `yidam lint --resolve` now keep the entry with the finding it is about.
How many findings pass the gate does not change. The file format does not change either.

`yidam propose` reads a recorded question in the same way. It no longer closes one because its finding ends
differently.
