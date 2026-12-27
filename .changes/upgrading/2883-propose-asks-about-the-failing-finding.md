### `propose` asks about the finding that fails the gate

**The next `yidam propose` may replace questions you hold (#2883).** A node can have several findings of
one check. `propose` could ask about one that the baseline forgives, and say nothing of the one that fails.
It now asks about the first finding that fails.

A question about a fixed finding now closes while another of its check on the node still fails. The same
run drafts an `open:` for the one that fails. Before, the old question stayed.

Many findings name or count other nodes, so their words can change. A question whose words `lint` no
longer reports is replaced in the same way.

**A question whose check was not asked is no longer closed (#2862).** Some builds leave out the two typed
calculator checks. Such a build drafted a `close:` that said the finding was gone. It now leaves the
question standing. A question whose check no build knows stays too, and removing it is yours.
