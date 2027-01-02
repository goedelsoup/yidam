### `yidam migrate move-property` and `move-edge` print a name that `--assign` accepts

Each command refuses a value or a link it cannot place, and prints an `--assign` for it. For a node in a
directory below its class, the message gave only the file name. `--assign` then read that name as another
node, or as none.

The message now gives the path below the class, such as `--assign up/tailwater=<gage>`. The instances it lists
to choose from are named in the same way. What `--assign` accepts does not change.

A script that reads these messages sees a longer name for such a node. For every other node the text is the
same.
