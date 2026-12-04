### `cluster network-policy` can write Cilium policies

**`--flavour cilium` writes `CiliumNetworkPolicy`, naming the remote and the vault by host (#1255).**

`--remote <URL>` names the git remote for that flavour, and overrides `[cluster] remote`.
The default, `--flavour plain`, is the output you have today, unchanged.

**What changes for you: nothing, unless you run Cilium and want names instead of CIDRs.**
Regenerate with `--flavour cilium`, and list the new file in place of the old one.
You can then drop the `executor`, `vault` and `sts` lists from `[cluster.egress]`.
Keep `remote`, since the internet pods still take it as an `except` list.
The flavour refuses `--executor`, `--vault-cidr` and `--sts-cidr`.
