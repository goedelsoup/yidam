#!/bin/sh
# placement — whether each compute instance sits on a network its own account owns.
#
# The contract it runs under: it stands in a tree holding exactly what the manifest says it
# reads, it is handed the resolved corpus at $YIDAM_GRAPH, and it writes under $YIDAM_OUT.
#
# It invents no value. Every row joins two `owned-by` edges that are already committed: the
# instance's, and the one on the network it is `attached-to`.

set -eu

out="$YIDAM_OUT/.yidam/computed"
mkdir -p "$out"

if [ -z "${YIDAM_GRAPH:-}" ]; then
  echo "placement: no resolved corpus. Does this step's \`reads\` cover .yidam/corpus?" >&2
  exit 1
fi

awk -F'\t' '
# A node is named in the reference grammar, `compute-instance/api-host`: the corpus prefix and
# the extension come off its repository-relative path.
function id(p) {
  if (substr(p, 1, length(prefix)) == prefix) p = substr(p, length(prefix) + 1)
  if (substr(p, length(p) - 3) == ".yml") p = substr(p, 1, length(p) - 4)
  return p
}

$1 == "corpus_dir" { prefix = $2 "/"; next }

$1 == "node" && $3 == "compute-instance" { instances[++n] = id($2); next }

# Columns: path, index, relationship, target as written, target resolved, whether it exists.
$1 == "link" && $4 == "owned-by"    { owner[id($2)] = id($6); next }
$1 == "link" && $4 == "attached-to" { network[id($2)] = id($6); next }

END {
  printf "# Computed by the `placement` calculator and committed by `yidam run`.\n"
  printf "# Recomputed from the corpus; edit the corpus, not this file.\n"
  printf "format_version: 1\n"
  printf "method:\n"
  printf "  rule: |\n"
  printf "    For each compute instance, the account that owns it and the account that owns the\n"
  printf "    network it is attached to. `crosses_account` is true when they differ.\n"
  printf "  reads: [\"compute-instance -owned-by-> account\", \"compute-instance -attached-to-> network -owned-by-> account\"]\n"
  printf "signals:\n"
  for (i = 1; i <= n; i++) {
    nd = instances[i]
    acct = (nd in owner) ? owner[nd] : "none"
    net = (nd in network) ? network[nd] : "none"
    nacct = (net in owner) ? owner[net] : "none"
    crosses = (acct != nacct) ? "true" : "false"
    if (crosses == "true") x++
    printf "  - node: %s\n", nd
    printf "    account: %s\n", acct
    printf "    network: %s\n", net
    printf "    network_account: %s\n", nacct
    printf "    crosses_account: %s\n", crosses
  }
  printf "summary:\n"
  printf "  instances: %d\n", n
  printf "  crossing_accounts: %d\n", x + 0
}
' "$YIDAM_GRAPH" > "$out/placement.yml"
