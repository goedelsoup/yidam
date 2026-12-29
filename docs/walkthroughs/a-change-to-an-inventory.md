# A change to an inventory

*One commit to an inventory, read through the rules another corpus wrote, at both ends of
the commit.*

The subject is [`examples/cloud-inventory/`](../../examples/cloud-inventory/README.md), and
the rules are `examples/fleet-controls` beside it. The [controls
walkthrough](controls-over-an-inventory.md) reads that pair once, at one state, and this page
starts where it ends. The design is
[RFC-0085](../rfcs/0085-a-change-is-read-at-two-revisions.md); this page is its reference
case. Every transcript is output from a run inside cloud-inventory after the setup below.

With nothing installed, you can browse [the inventory](https://goedelsoup.github.io/yidam/main/corpora/cloud-inventory/) and [the rules](https://goedelsoup.github.io/yidam/main/corpora/fleet-controls/) as pages.

<details>
<summary>Runnable example · Set up cloud-inventory locally</summary>

[Install the CLI](../installation.md). Start at the root of a clean [template checkout](https://github.com/goedelsoup/yidam).
Use a temporary directory because the exercise replaces the dependency file and deletes an account.

```sh
work=$(mktemp -d) && cp -R examples/fleet-controls "$work/" && cd "$work"
git init -q -b main cloud-inventory && cd cloud-inventory
yidam init --example cloud-inventory
```

The rules start as a directory of files. The setup under [The pair, pinned](#the-pair-pinned) creates their first commit. Run the walkthrough commands from `cloud-inventory`.

</details>

## The question

A reviewer is handed a commit to the inventory. It closes a GCP project, adds a batch host to
the AWS account, renames a VPC and moves an instance to another zone. The reviewer does not
own the ownership policy and has not read its controls. The question is short: what did this
commit do to the controls?

`intersect run` answers a different question. It says what the controls say about the
inventory as it is now. To learn what changed, a reader runs it twice, once at each commit,
and compares the two reports by eye.

## The pair, pinned

`intersect diff` reads the binding at two commits of the host. Every seat it reads has to
have a state at each commit. A live path dependency has none: the sibling directory on disk
is the same directory at both commits, so the diff refuses it by name. In this repository
fleet-controls is exactly that, a live path. The setup below therefore commits fleet-controls
as a repository of its own, pins the inventory's dependency to that commit, and commits the
pin. Then it makes the change, as one commit.

<!-- transcript-setup -->
```sh
# The rules, at a commit of their own, and the inventory pinned to it.
git -C ../fleet-controls init -q
git -C ../fleet-controls add -A
git -C ../fleet-controls -c user.name=Example -c user.email=example@yidam.test \
  commit -q -m "genesis: the fleet-controls example"
rules=$(git -C ../fleet-controls rev-parse HEAD)
printf '[dependencies.fleet-controls]\npath = "../fleet-controls"\nrev = "%s"\n' "$rules" \
  > .yidam/tonpa.toml
yidam tonpa install
printf '.yidam/tonpa/*/\n' >> .gitignore
git add -A
git -c user.name=Example -c user.email=example@yidam.test commit -q -m "chore: pin the rules"

# The change, as one commit.
git rm -q .yidam/corpus/account/platform-prod.yml
cat > .yidam/corpus/compute-instance/batch-worker.yml <<'NODE'
class: compute-instance
label: batch-worker
description: |
  The host the nightly batch jobs run on. [verified]
properties:
  provider: aws
  zone: eu-west-1a
  machine_type: c6i.xlarge
  created: 2026-11-02
  claim_tag: verified
links:
  - target: ../compute-instance.ont.yml
    relationship: instance-of
  - target: ../../catalog/aws-config.md
    relationship: sourced-from
  - target: ../account/workloads-prod.yml
    relationship: owned-by
  - target: ../network/workloads-core.yml
    relationship: attached-to
NODE
yidam rename network/workloads-main network/workloads-core
sed -i.bak 's/zone: eu-west-1b/zone: eu-west-1c/' .yidam/corpus/compute-instance/api-host.yml
rm .yidam/corpus/compute-instance/api-host.yml.bak
git add -A
git -c user.name=Example -c user.email=example@yidam.test \
  commit -q -m "fix: platform-prod is closed, and batch-worker joins workloads-prod"
```

The commit does four things. It removes `account/platform-prod`. It adds
`compute-instance/batch-worker`, owned by `account/workloads-prod`. It renames
`network/workloads-main` to `network/workloads-core` with `yidam rename`, which writes a
`moved-from:` line into the renamed file. It moves `compute-instance/api-host` from
`eu-west-1b` to `eu-west-1c`.

It does not touch `build-runner` or `platform-default`. Both were owned by the project the
commit closes, and both files still name it in their `owned-by` entry.

After this edit, `yidam graph-check` reports three broken links to `platform-prod`.
Leave them in place for the comparison. The next command shows how losing that owner changes the verdicts.

## The diff

<!-- transcript-default-build -->
```console
$ yidam intersect diff controls HEAD~1..HEAD
intersect diff controls  7fc0ccc..af1bd0f
seats:
  binding  unchanged
  subject .  moved
  layer fleet-controls (fleet-controls, role fleet)  unchanged  pin 4f56f15d977ab5a6782e36d3fdd72d6a6a9ec880
layer fleet-controls:
  entered  compute-instance/batch-worker (added)
  left     account/platform-prod (removed)
  moved    network/workloads-main -> network/workloads-core
  carried  5
  link lost    holds account/platform-prod -> compute-instance/build-runner (endpoint-left)
  link lost    holds account/platform-prod -> network/platform-default (endpoint-left)
  link gained  holds account/workloads-prod -> compute-instance/batch-worker (endpoint-entered)
  value    compute-instance/api-host  asset.placement  "eu-west-1b" -> "eu-west-1c"
norms:
  fleet-controls control/commissioning-review  no transition, applies to 2 at both
  fleet-controls control/holding-ceiling:
    applies  left account/platform-prod (absent)
    applies  carried 1
  fleet-controls control/holdings:
    applies  left account/platform-prod (absent)
    applies  carried 1
  fleet-controls control/single-owner:
    applies  entered compute-instance/batch-worker (absent)
    applies  carried 4
    verdict  compute-instance/batch-worker  - -> satisfied (absent)
    verdict  compute-instance/build-runner  satisfied -> violated
    verdict  network/platform-default  satisfied -> violated
    verdicts unchanged 2
gaps:
  carried  3
```

It reads in three parts.

**The seats.** The binding did not change, and neither did the rule corpus: its pin is the
same commit at both ends. Only the subject moved. So whatever the rest of the report says,
the inventory's commit is the cause, because nothing else changed.

**The change, in the role's words.** One bound node entered, one left, one moved, and five
were carried across. The move is the rename, and the report says so with no other row: the
renamed network is not an entry and a departure. The links are written in the role's
`holds`, not the inventory's `owned-by`, and from the owner's end. Two were lost, because
their owner left the bound set. The two asset files still write their `owned-by` entry, which
lint would call a broken link. Here it is the fact the rules care about: nobody holds those
assets. The `holds` link from `workloads-prod` to the renamed network is in neither list,
because its only change is a renamed end. The zone change shows as a value of the role's
`asset.placement`, though no control reads it today.

**The transitions, per control.** `single-owner` turned `violated` on `build-runner` and
`platform-default`. That is the answer to the question. The commit edited neither asset. It
removed their owner, and the rule corpus's own rule says what that cost, without knowing what
an account or a project is. `batch-worker` entered `satisfied`, and its `from` side is empty
with the reason `absent`: it was not in the inventory at the base. The two unchanged verdicts
are `api-host` and the renamed network. `commissioning-review` has nothing to say, and says it
on one line: the new host was commissioned after the review date, so it is not in scope at
either end.

`holdings` and `holding-ceiling` each lost `platform-prod`. In a build with the typed
calculator arm each also gives a number for each owner, and the report then has these rows:

```text
    quantity account/workloads-prod headroom  1 -> 0
    quantity account/platform-prod headroom  1 -> - (absent)
    quantity account/workloads-prod assets_held  2 -> 3
    quantity account/platform-prod assets_held  2 -> - (absent)
```

`workloads-prod` now holds three assets, so it is at the ceiling of three with no headroom
left. The default build declines both measures at both ends, as `intersect run` does, so the
block above prints no quantity. The CLI suite asserts these four rows under the typed arm, and
every other row and count of this report under both builds, as JSON.

The three gaps are carried: the two `unbound-term` gaps on `network`, and `ruling`, a class of
the inventory no role class fills. The binding was not changed, so it cost what it cost
before.

`intersect diff` exits zero here. A transition to `violated` is a row, not a failure, as a
`violated` verdict is for `intersect run`. It exits non-zero only when a state could not be
read in full.

## Two runs, side by side

The alternative is `intersect run` at each commit. This is the run at the head, which is the
working tree here:

<!-- transcript-default-build -->
```console
$ yidam intersect run controls
controls: subject `.` (local), layer `fleet-controls` role `fleet` (4f56f15d977ab5a6782e36d3fdd72d6a6a9ec880)

  control/commissioning-review  partial (unasked: network)
    compute-instance/api-host
    compute-instance/build-runner

  control/holding-ceiling  aligned
    parameters: ceiling=3
    account/workloads-prod
    measures declined: The typed calculator arm is compiled out of this binary. It is evaluated by a build carrying `--features calculators-gluon`, which RFC-0042 keeps outside the default set because it costs 71 packages and +6.8 MB on the binary `install.sh` downloads — so this declaration is correct and this build is not the one that runs it

  control/holdings  aligned
    account/workloads-prod
    measures declined: The typed calculator arm is compiled out of this binary. It is evaluated by a build carrying `--features calculators-gluon`, which RFC-0042 keeps outside the default set because it costs 71 packages and +6.8 MB on the binary `install.sh` downloads — so this declaration is correct and this build is not the one that runs it

  control/single-owner  aligned
    compute-instance/api-host  satisfied
    compute-instance/batch-worker  satisfied
    compute-instance/build-runner  violated
    network/platform-default  violated
    network/workloads-core  satisfied

  gaps:
    unbound-term  asset.commissioned  on network  (control/commissioning-review)
    unbound-term  asset.placement  on network
    unbound-subject-class  on ruling
```

The run at the base is the [controls walkthrough](controls-over-an-inventory.md)'s, all four
assets satisfied. To get it for a real commit a reader checks the base out, and the pinned
rules with it, and runs again.

Set side by side, the two runs carry the two `violated` rows, and a careful reader finds them.
Three things are missing from the pair, and each is a question the reviewer would then answer
by reading the commit itself.

- **Which rows are the same node.** `network/workloads-main` is in the first run and
  `network/workloads-core` in the second. Nothing in either report says they are one network.
  The diff says it once, under `moved`, and counts its verdict as unchanged.
- **Why the verdicts turned.** The runs show `build-runner` violated and do not say what
  changed under it. The diff names the lost `holds` link and its reason: the owner left.
- **What the change did that no control reads.** The zone moved, and no run reports a value.
  The diff lists it under the role's term, so a control that reads `placement` later has its
  input already shown.

## What the reference case found

RFC-0085's falsifier asks whether this report answers "what did this commit do to the
controls" better than the two runs. On this commit it does, but the margin is in the first
part of the report, not in the third. The two violated rows are in both readings. What the
diff adds is the identity of the renamed network, and the lost link that explains the two
violations without opening the commit. A join of two `run` reports could carry the
transitions. It could not carry those, because neither report holds the identity or the links.

The case is small: six bound nodes, four controls and one layer. At this size the two runs fit on
one screen, and the diff's report is longer than the answer it contains. The shape earns its
length as the inventory grows, and this example does not show that.

It found one more thing. The pair needs a pin, and the pin costs a setup. The in-repository
pair cannot be read as it sits, because its rule layer is a live path. This page commits the
rule corpus and pins it before anything else. That is open question 8's cost, paid once on
this page. It is real, and it is the one part of the page a reader cannot do in the
repository as cloned. It is not large enough to argue for reading a live path at the host's
commit: the setup is eight lines, and a host that depends on its rules by pin, as a real one
would, pays nothing.

## What this example does not show

- **A change to the rules.** Here the rule corpus held still. A change that moves the pin is
  read at both pins, from the sibling, and the seat listing names the rules as the seat that
  moved. That is suite-tested over a scratch pair, not shown here.
- **A changed binding.** The binding seat is unchanged here. A pure rename that renames a
  bound class, with the binding following, is suite-tested over a scratch pair, and reports
  only moves.
- **A measured quantity in this page's own transcript.** The shipped build declines both
  measures, so the four quantity rows above are quoted from the typed build, not re-run here.
