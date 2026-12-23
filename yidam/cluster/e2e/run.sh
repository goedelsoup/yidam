#!/usr/bin/env bash
# cluster-e2e: run two examples on a real cluster, and check the remote (#1237, #1235, #2143).
#
#   mise run cluster-e2e
#
# Everything else that tests `yidam cluster` calls the library a pod calls, against a bare repo
# on disk. Nothing there shows that Argo accepts the YAML, that each mount lands where its
# command reads it, that the image holds what a pod needs, that the run account's RBAC is
# enough, or that a restricted namespace and the egress policies leave the pods working. This
# script runs the whole thing on kind and finds out.
#
# What it builds:
#
#   - a kind cluster with Calico or Cilium in place of kindnet, which enforces no NetworkPolicy
#   - Argo Workflows at a pinned version, its executor settings fit for `restricted`
#   - a git server holding streamflow, with a read key and a write key: in its own namespace
#     under Calico, outside the cluster under Cilium (see `the remote` below)
#   - the streamflow overlay, as `yidam/cluster/overlays/streamflow` ships it, with a freshly
#     generated CronWorkflow and egress policy, in a namespace that enforces `restricted`
#   - Argo Events at a pinned version, a JetStream EventBus, the `streamflow-on-push` overlay
#     with a freshly generated `--on-push webhook`, and a hook on the remote that posts each push
#   - cloud-inventory beside streamflow, in the same namespace and on the same git server, with
#     an overlay made from streamflow's by renaming the corpus: no example but streamflow ships one
#
# streamflow is changed in one place before it is pushed: `disclosure-envelope` establishes
# rather than computes, so the run has an epistemic step to propose (as cluster_run.rs does).
#
# After its on-push runs, a person drops the `after` that orders disclosure-envelope behind
# travel-tier, and a run made by hand lands both from one pin. The second lander is refused
# because the first moved what it reads, and the next admitted run lands it.
#
# cloud-inventory is the second corpus because its one calculator, `placement`, reads a join
# streamflow's do not: an instance's `owned-by` account against the account owning the network
# it is `attached-to`. A person re-attaching one instance to the other account's network changes
# that answer for that instance alone, which a recompute either gets right or does not.
#
# Every check reads the remote or the cluster's record of what ran, never a pod's log. A pod's
# log is not provenance (docs/cluster-runs.md).
#
# Environment:
#
#   YIDAM_E2E_CNI        calico (default) or cilium: which CNI enforces the egress policy, and
#                        so which `--flavour` of `yidam cluster network-policy` is applied
#   YIDAM_E2E_IMAGE      an image already built from yidam/cluster/Dockerfile; built if unset
#   YIDAM_E2E_KEEP=1     leave the cluster up afterwards, to look around (1/true, 0/false)
#   YIDAM_E2E_ARTIFACTS  where to write diagnostics on failure (default: a temp dir)
#   YIDAM_E2E_BREAK      a deliberate defect, to show the job can go red:
#                          drop-git-read  submit the run without the git-read mount
#   YIDAM_E2E_RUN_SECS   how long the run may take (default 1800)
#   YIDAM_E2E_STALL_SECS how long the run may go without progress (default 180)
set -euo pipefail

ROOT=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
HERE="$ROOT/yidam/cluster/e2e"

# Pinned. Argo 3.6 is the floor the generated `synchronization.mutexes` needs.
ARGO_VERSION=v4.1.4
CALICO_VERSION=v3.32.2
# Installed with helm, which `mise run cluster-e2e` pins beside kind and kubectl.
CILIUM_VERSION=1.20.5
ARGO_EVENTS_VERSION=v1.9.11
# A JetStream version that Argo Events release lists in its controller config.
NATS_VERSION=2.10.29

CLUSTER=yidam-e2e
NS=yidam-e2e
# The corpus every section below reads, until the last one moves to SECOND. `yidam`, `rgit`,
# `submit` and `REMOTE` follow it.
CORPUS=streamflow
SECOND=cloud-inventory
CNI=${YIDAM_E2E_CNI:-calico}
# Under Cilium the remote is a container on kind's docker network, named by CoreDNS.
GIT_CONTAINER=yidam-e2e-git
case "$CNI" in
  calico) GIT_HOST=git.git-server.svc.cluster.local ;;
  cilium) GIT_HOST=git.e2e.test ;;
  *)
    printf 'error: YIDAM_E2E_CNI=%s is not calico or cilium\n' "$CNI" >&2
    exit 1
    ;;
esac
remote_for() { printf 'git@%s:/srv/git/%s.git' "$GIT_HOST" "$1"; }
REMOTE=$(remote_for "$CORPUS")
VAULT_URL=file:///var/yidam/vault
BREAK=${YIDAM_E2E_BREAK:-}
RUN_TIMEOUT=${YIDAM_E2E_RUN_SECS:-1800}
# Longer than the controller takes to start the next pod, which is seconds.
STALL_SECONDS=${YIDAM_E2E_STALL_SECS:-180}

WORK=$(mktemp -d "${TMPDIR:-/tmp}/yidam-e2e.XXXXXX")
ARTIFACTS=${YIDAM_E2E_ARTIFACTS:-$WORK/artifacts}
mkdir -p "$ARTIFACTS"

failures=0
log() { printf '\n== %s\n' "$*"; }
pass() { printf 'ok    %s\n' "$*"; }
fail() {
  printf 'FAIL  %s\n' "$*"
  failures=$((failures + 1))
}
die() {
  printf 'error: %s\n' "$*" >&2
  exit 1
}

case "${YIDAM_E2E_KEEP:-}" in
  "" | 0 | false) KEEP=0 ;;
  1 | true) KEEP=1 ;;
  *) die "YIDAM_E2E_KEEP=${YIDAM_E2E_KEEP} is not 1, true, 0 or false" ;;
esac

case "$BREAK" in
  "" | drop-git-read) ;;
  *) die "YIDAM_E2E_BREAK=$BREAK is not a break this script knows" ;;
esac

tools="docker kind kubectl jq git ssh-keygen tar openssl"
[ "$CNI" = cilium ] && tools="$tools helm"
for tool in $tools; do
  command -v "$tool" >/dev/null || die "$tool is not on PATH"
done

# A bind mount of $WORK must show the files the script writes there (#2199). On macOS, $TMPDIR is
# under /var/folders, which Rancher Desktop and colima may not share into their VM: the mount then
# appears and is empty, and the run fails later with "not a yidam repository". The probe image is
# the one git-server's Dockerfile builds from, so the check pulls nothing the run would not.
PROBE_IMAGE=alpine:3.22
probe_name=".bind-probe.$$"
printf 'probe\n' >"$WORK/$probe_name"
if ! docker info >/dev/null 2>&1; then
  rm -rf "$WORK"
  die "Docker is not running: start the Docker host, then run again"
fi
# The container prints "found" when the mount shows the marker. Its own exit status is 0 either
# way, so a non-zero status from docker run means docker itself failed, not an empty mount.
probe_rc=0
probe_seen=$(docker run --rm -v "$WORK:/yidam-e2e-probe:ro" "$PROBE_IMAGE" \
  sh -c 'if test -f "$1"; then echo found; fi' sh "/yidam-e2e-probe/$probe_name") || probe_rc=$?
rm -f "$WORK/$probe_name"
if [ "$probe_rc" -ne 0 ]; then
  rm -rf "$WORK"
  die "the bind-mount check could not run $PROBE_IMAGE (docker run exited $probe_rc, see above)"
fi
if [ "$probe_seen" != found ]; then
  rm -rf "$WORK"
  die "the Docker VM cannot see $WORK: a bind mount of it is empty. Its parent is TMPDIR (${TMPDIR:-unset}), which the Docker host does not share. Set TMPDIR to a shared path, for example: mkdir -p \"\$HOME/.cache/yidam-e2e-tmp\" && TMPDIR=\"\$HOME/.cache/yidam-e2e-tmp\" mise run cluster-e2e"
fi

# ── teardown ──────────────────────────────────────────────────────────────────

diagnose() {
  log "diagnostics in $ARTIFACTS"
  kubectl get workflows -n "$NS" -o yaml >"$ARTIFACTS/workflows.yml" 2>&1 || true
  kubectl get pods -A -o wide >"$ARTIFACTS/pods.txt" 2>&1 || true
  kubectl get events -A --sort-by=.lastTimestamp >"$ARTIFACTS/events.txt" 2>&1 || true
  kubectl logs -n argo deploy/workflow-controller >"$ARTIFACTS/workflow-controller.log" 2>&1 || true
  kind export logs "$ARTIFACTS/kind" --name "$CLUSTER" >/dev/null 2>&1 || true
  if [ "$CNI" = cilium ]; then
    kubectl get ciliumnetworkpolicies -n "$NS" -o yaml >"$ARTIFACTS/cnp.yml" 2>&1 || true
    kubectl -n kube-system logs ds/cilium --all-containers >"$ARTIFACTS/cilium.log" 2>&1 || true
    kubectl -n kube-system get configmap coredns -o yaml >"$ARTIFACTS/coredns.yml" 2>&1 || true
    docker logs "$GIT_CONTAINER" >"$ARTIFACTS/git-server.log" 2>&1 || true
  fi
}

finish() {
  status=$?
  if [ "$status" -ne 0 ]; then
    diagnose
  fi
  if [ "$KEEP" = 1 ]; then
    echo "kept: kind cluster $CLUSTER, work dir $WORK"
  else
    kind delete cluster --name "$CLUSTER" >/dev/null 2>&1 || true
    docker rm -f "$GIT_CONTAINER" >/dev/null 2>&1 || true
    rm -rf "$WORK"
  fi
  exit "$status"
}
trap finish EXIT

# ── images ────────────────────────────────────────────────────────────────────

if [ -n "${YIDAM_E2E_IMAGE:-}" ]; then
  IMAGE=$YIDAM_E2E_IMAGE
else
  # Not `latest`: a pod pulls `latest` on every start, and kind's node has no registry to
  # pull from. Any other tag is used as loaded.
  IMAGE=yidam-cluster:e2e
  log "building $IMAGE"
  docker build -f "$ROOT/yidam/cluster/Dockerfile" -t "$IMAGE" "$ROOT"
fi
log "building the git server"
docker build -q -t yidam-e2e-git:local "$HERE/git-server" >/dev/null

# The generator, run from the image under test rather than a host build: one binary, one
# build, and it is the binary the pods run.
yidam() {
  docker run --rm -v "$WORK/$CORPUS:/$CORPUS:ro" -w "/$CORPUS" \
    -e GIT_CONFIG_COUNT=1 -e GIT_CONFIG_KEY_0=safe.directory -e GIT_CONFIG_VALUE_0='*' \
    "$IMAGE" "$@"
}

# ── cluster ───────────────────────────────────────────────────────────────────

log "creating kind cluster $CLUSTER"
kind delete cluster --name "$CLUSTER" >/dev/null 2>&1 || true
kind create cluster --name "$CLUSTER" --config "$HERE/kind.yaml"
kubectl config use-context "kind-$CLUSTER" >/dev/null

case "$CNI" in
  calico)
    log "installing Calico $CALICO_VERSION"
    kubectl apply -f "https://raw.githubusercontent.com/projectcalico/calico/$CALICO_VERSION/manifests/calico.yaml" >/dev/null
    kubectl -n kube-system rollout status daemonset/calico-node --timeout=10m
    ;;
  cilium)
    # The values Cilium's kind guide gives. Its DNS proxy, which `toFQDNs` needs, is on by
    # default. kube-proxy stays. The operator defaults to two replicas that refuse to share
    # a node, and kind has one node, so the second would wait for ever.
    log "installing Cilium $CILIUM_VERSION"
    helm install cilium cilium --repo https://helm.cilium.io/ --version "$CILIUM_VERSION" \
      --kube-context "kind-$CLUSTER" --namespace kube-system \
      --set image.pullPolicy=IfNotPresent --set ipam.mode=kubernetes \
      --set operator.replicas=1 >/dev/null
    kubectl -n kube-system rollout status daemonset/cilium --timeout=10m
    kubectl -n kube-system rollout status deployment/cilium-operator --timeout=5m
    ;;
esac
kubectl wait --for=condition=Ready node --all --timeout=5m

if [ "$CNI" = calico ]; then
  kind load docker-image --name "$CLUSTER" "$IMAGE" yidam-e2e-git:local
else
  kind load docker-image --name "$CLUSTER" "$IMAGE"
fi

log "installing Argo Workflows $ARGO_VERSION"
kubectl create namespace argo
kubectl apply -n argo --server-side \
  -f "https://github.com/argoproj/argo-workflows/releases/download/$ARGO_VERSION/install.yaml" >/dev/null
# Argo adds its own `init` and `wait` containers to every pod, and takes their settings from
# here rather than from the workflow. `restricted` requires them too (docs/cluster-runs.md).
# The store for archived pod logs, and the controller's setting that archives to it. The logs
# are for a person reading the kept cluster in Argo's UI; no check below reads one.
kubectl -n argo apply -f "$HERE/artifact-store.yml"
kubectl -n argo rollout status deployment/s3 --timeout=5m
# Both settings are in a file, not built in a command substitution: macOS's bash 3.2 loses
# the quoting inside a multi-line `"$( … )"`, brace-expands the `{name: …, key: …}` there,
# and patched in something else (#2161).
kubectl -n argo patch configmap workflow-controller-configmap --type merge \
  --patch-file "$HERE/workflow-controller.patch.yml"
kubectl -n argo rollout restart deployment/workflow-controller
kubectl -n argo rollout status deployment/workflow-controller --timeout=5m

# ── the remote ────────────────────────────────────────────────────────────────

#
# Under Calico the git server is a pod, and the policy places it by its pod IP.
#
# Under Cilium the policy places it by name alone (#1255). Cilium's `toFQDNs` gives an address
# the identity of the name it was resolved from, and a pod IP keeps its own identity, so a rule
# for a name never matches a pod. The git server is a container on kind's docker network, which
# the node routes to as it would to any host outside the cluster, and CoreDNS answers its name.

log "starting the git server"
mkdir -p "$WORK/keys"
ssh-keygen -q -t ed25519 -N '' -C host -f "$WORK/keys/host"
ssh-keygen -q -t ed25519 -N '' -C read -f "$WORK/keys/read"
ssh-keygen -q -t ed25519 -N '' -C write -f "$WORK/keys/write"
case "$CNI" in
  calico)
    kubectl create namespace git-server
    kubectl -n git-server create secret generic git-server-keys \
      --from-file=ssh_host_ed25519_key="$WORK/keys/host" \
      --from-file=read.pub="$WORK/keys/read.pub" \
      --from-file=write.pub="$WORK/keys/write.pub"
    kubectl -n git-server apply -f "$HERE/git-server.yml"
    kubectl -n git-server rollout status deployment/git --timeout=5m
    GIT_POD=$(kubectl -n git-server get pod -l app=git -o jsonpath='{.items[0].metadata.name}')
    GIT_IP=$(kubectl -n git-server get pod "$GIT_POD" -o jsonpath='{.status.podIP}')
    [ -n "$GIT_IP" ] || die "the git server has no pod IP"
    ;;
  cilium)
    # The files the pod's secret mount holds, under the same names.
    mkdir -p "$WORK/git-server-keys"
    cp "$WORK/keys/host" "$WORK/git-server-keys/ssh_host_ed25519_key"
    cp "$WORK/keys/read.pub" "$WORK/keys/write.pub" "$WORK/git-server-keys/"
    docker rm -f "$GIT_CONTAINER" >/dev/null 2>&1 || true
    docker run -d --name "$GIT_CONTAINER" --network kind \
      -v "$WORK/git-server-keys:/etc/git-server:ro" yidam-e2e-git:local >/dev/null
    deadline=$((SECONDS + 60))
    # A count, not `grep -q`: under pipefail, docker killed by a grep that stopped reading fails it.
    until [ "$(docker logs "$GIT_CONTAINER" 2>&1 | grep -c 'Server listening')" -gt 0 ]; do
      [ "$SECONDS" -lt "$deadline" ] || die "the git server's sshd never listened"
      sleep 1
    done
    GIT_IP=$(docker inspect -f '{{(index .NetworkSettings.Networks "kind").IPAddress}}' "$GIT_CONTAINER")
    [ -n "$GIT_IP" ] || die "the git server has no address on the kind network"
    # The name, as a pod resolves it: a hosts block ahead of the rest of the server block.
    # Nothing else answers for e2e.test, so every other name falls through.
    kubectl -n kube-system get configmap coredns -o json \
      | jq --arg ip "$GIT_IP" --arg host "$GIT_HOST" '
          .data.Corefile |= sub("^\\.:53 \\{\\n"; ".:53 {\n    hosts {\n       \($ip) \($host)\n       fallthrough\n    }\n")' \
      >"$WORK/coredns.json"
    jq -e --arg host "$GIT_HOST" '.data.Corefile | contains($host)' "$WORK/coredns.json" >/dev/null \
      || die "CoreDNS's Corefile does not open with .:53, so $GIT_HOST was not added"
    kubectl apply -f "$WORK/coredns.json" >/dev/null
    kubectl -n kube-system rollout restart deployment/coredns
    kubectl -n kube-system rollout status deployment/coredns --timeout=5m
    ;;
esac

# A command on the git server, as root. `-i` passes stdin, which only a caller that means to
# feed it asks for: inside a `while read` loop it would eat the loop's input.
on_remote() {
  local stdin=()
  if [ "$1" = -i ]; then
    stdin=(-i)
    shift
  fi
  case "$CNI" in
    calico) kubectl -n git-server exec ${stdin[@]+"${stdin[@]}"} "$GIT_POD" -- "$@" ;;
    cilium) docker exec ${stdin[@]+"${stdin[@]}"} "$GIT_CONTAINER" "$@" ;;
  esac
}

# git on the remote, as the remote sees itself. Every assertion below goes through this.
# Count its lines with `grep -c`. Under pipefail, `grep -q` stops reading and fails what matched.
rgit() {
  on_remote git -c safe.directory='*' -C "/srv/git/$CORPUS.git" "$@"
}

# The corpus's tracked files, as the test suites materialize an example, at $WORK/$CORPUS.
copy_example() {
  git -C "$ROOT" ls-files -z "examples/$CORPUS" | tar --null -cf - -C "$ROOT" -T - | tar -xf - -C "$WORK"
  mv "$WORK/examples/$CORPUS" "$WORK/$CORPUS"
  [ -f "$WORK/$CORPUS/.yidam/capabilities.toml" ] || die "$CORPUS was not copied, or runs nothing: no capabilities.toml"
}

# $WORK/$CORPUS committed as its genesis, and cloned bare onto the remote. Sets SEED.
push_seed() {
  (
    cd "$WORK/$CORPUS"
    git init -q -b main
    git add -A
    git -c user.name=Example -c user.email=example@yidam.test commit -qm "genesis: the $CORPUS example"
    git bundle create -q "$WORK/$CORPUS.bundle" main
  )
  # Copied as a file, not piped through `on_remote -i`: `kubectl exec -i` can close before the
  # last of a binary stream arrives, and a short bundle fails the clone with "early EOF".
  case "$CNI" in
    calico) kubectl cp "$WORK/$CORPUS.bundle" "git-server/$GIT_POD:/tmp/$CORPUS.bundle" ;;
    cilium) docker cp "$WORK/$CORPUS.bundle" "$GIT_CONTAINER:/tmp/$CORPUS.bundle" ;;
  esac
  on_remote sh -c "
    git clone -q --bare /tmp/$CORPUS.bundle /srv/git/$CORPUS.git &&
    git -C /srv/git/$CORPUS.git remote remove origin &&
    chown -R git:git /srv/git/$CORPUS.git"
  SEED=$(rgit rev-parse refs/heads/main)
  pass "remote seeded with $CORPUS at $SEED"
}

log "pushing $CORPUS to the remote"
copy_example
manifest="$WORK/$CORPUS/.yidam/capabilities.toml"
awk '
  /^\[/ { inside = ($0 == "[capability.disclosure-envelope]") }
  inside && !done && /^verb *= *"compute"/ { sub(/"compute"/, "\"establish\""); done = 1 }
  { print }
' "$manifest" >"$manifest.new"
mv "$manifest.new" "$manifest"
# An edit that matched nothing would leave a run with no epistemic step, and the proposal
# assertions would fail for a reason that is not the cluster's.
awk '/^\[/ { inside = ($0 == "[capability.disclosure-envelope]") } inside && /^verb *= *"establish"/ { found = 1 } END { exit !found }' "$manifest" \
  || die "disclosure-envelope was not switched to establish"
push_seed

# ── the corpus's namespace ────────────────────────────────────────────────────

log "creating $NS (restricted)"
kubectl create namespace "$NS"
kubectl label namespace "$NS" \
  pod-security.kubernetes.io/enforce=restricted \
  pod-security.kubernetes.io/warn=restricted
kubectl -n "$NS" apply -f "$HERE/artifact-access.yml"

DEFAULT_CLASS=$(kubectl get storageclass -o json \
  | jq -r '.items[] | select(.metadata.annotations["storageclass.kubernetes.io/is-default-class"] == "true") | .metadata.name')
EXECUTOR=$(kubectl get endpointslice -n default -l kubernetes.io/service-name=kubernetes \
  -o jsonpath='{.items[0].endpoints[0].addresses[0]}')
[ -n "$EXECUTOR" ] || die "could not read the API server's endpoint address"
cp -R "$ROOT/yidam/cluster" "$WORK/cluster"

# The corpus's overlay at $WORK/cluster/overlays/$CORPUS, deployed into $NS.
deploy_overlay() {
  log "deploying the $CORPUS overlay into $NS"
  # The file-vault component claims `ReadWriteMany` with no storage class, which is the
  # cluster's to provide. kind's local-path provisioner offers only `ReadWriteOnce`, so the claim
  # is bound to a volume on the one node, one directory per corpus. The directory belongs to the
  # pods' uid: a hostPath ignores fsGroup.
  local vault=/var/local/yidam-vault/$CORPUS overlay="$WORK/cluster/overlays/$CORPUS"
  docker exec "$CLUSTER-control-plane" sh -c "mkdir -p $vault && chown 1000:1000 $vault"
  kubectl apply -f - <<EOF
apiVersion: v1
kind: PersistentVolume
metadata:
  name: yidam-e2e-vault-$CORPUS
spec:
  capacity:
    storage: 10Gi
  accessModes: ["ReadWriteMany"]
  storageClassName: "$DEFAULT_CLASS"
  persistentVolumeReclaimPolicy: Delete
  claimRef:
    namespace: $NS
    name: yidam-$CORPUS-vault
  hostPath:
    path: $vault
    type: Directory
EOF

  # The overlay, with the two generated files it lists regenerated for this cluster. The
  # schedule never comes round in a run; the CronWorkflow is also suspended once applied, and
  # each run below is submitted from it.
  yidam cluster workflow --cron "0 0 1 1 *" --image "$IMAGE" --remote "$REMOTE" --vault-url "$VAULT_URL" \
    >"$overlay/$CORPUS.cronworkflow.yml"
  case "$CNI" in
    calico)
      yidam cluster network-policy --vault-url "$VAULT_URL" --executor "$EXECUTOR/32" --remote-cidr "$GIT_IP/32" \
        >"$overlay/$CORPUS.netpol.yml"
      ;;
    cilium)
      # The remote by name only: `[cluster] remote`, with no executor address and no remote
      # CIDR. The config is written beside the corpus after the seed was bundled, so the remote
      # never holds it.
      printf '[cluster]\nremote = "%s"\n' "$REMOTE" >"$WORK/$CORPUS/.yidam/config.toml"
      yidam cluster network-policy --flavour cilium --vault-url "$VAULT_URL" \
        >"$overlay/$CORPUS.netpol.yml"
      ;;
  esac
  mkdir -p "$overlay/objects/secrets"
  cp "$WORK/keys/read" "$overlay/objects/secrets/git-read.key"
  cp "$WORK/keys/write" "$overlay/objects/secrets/git-write.key"
  printf '%s %s\n' "$GIT_HOST" "$(cut -d' ' -f1,2 "$WORK/keys/host.pub")" >"$overlay/objects/secrets/known_hosts"
  cp "$overlay/$CORPUS.cronworkflow.yml" "$overlay/$CORPUS.netpol.yml" "$ARTIFACTS/"

  kubectl apply -k "$overlay" -n "$NS"
  kubectl -n "$NS" patch cronworkflow "yidam-$CORPUS" --type merge -p '{"spec":{"suspend":true}}'
  kubectl -n "$NS" wait --for=jsonpath='{.status.phase}'=Bound "pvc/yidam-$CORPUS-vault" --timeout=2m
}
deploy_overlay

# ── runs ──────────────────────────────────────────────────────────────────────

# A Workflow made from the applied CronWorkflow's spec, which is what `argo submit --from
# cronwf/…` does: the run admits first, exactly as the schedule's would.
submit() {
  kubectl -n "$NS" get cronworkflow "yidam-$CORPUS" -o json \
    | jq --arg brk "$BREAK" '
        {apiVersion, kind: "Workflow",
         metadata: {generateName: "yidam-\(.metadata.labels["yidam.dev/corpus"])-", labels: .metadata.labels},
         spec: .spec.workflowSpec}
        | if $brk == "drop-git-read" then
            .spec.templates |= map(if .container then
              .container.volumeMounts |= map(select(.name != "git-read")) else . end)
          else . end' \
    | kubectl -n "$NS" create -f - -o jsonpath='{.metadata.name}'
}

# Wait for a workflow to end. Prints its phase. A run that never ends is reported as that,
# so a red job says whether it failed or timed out.
#
# A workflow Running with no pod Pending or Running is waiting on nothing: a `when` that never
# resolves leaves it so (#1237). That ends as `Stalled` after STALL_SECONDS, so a broken DAG
# fails on what it is rather than on RUN_TIMEOUT.
await() {
  local wf=$1 phase="" waited=0 idle=0 live
  while [ "$waited" -lt "$RUN_TIMEOUT" ]; do
    phase=$(kubectl -n "$NS" get workflow "$wf" -o jsonpath='{.status.phase}')
    case "$phase" in
      Succeeded | Failed | Error)
        echo "$phase"
        return
        ;;
    esac
    live=$(kubectl -n "$NS" get pods -l "workflows.argoproj.io/workflow=$wf" \
      --field-selector=status.phase!=Succeeded,status.phase!=Failed -o name | wc -l)
    if [ "$phase" = Running ] && [ "$live" -eq 0 ]; then
      idle=$((idle + 5))
      if [ "$idle" -ge "$STALL_SECONDS" ]; then
        echo "Stalled"
        return
      fi
    else
      idle=0
    fi
    sleep 5
    waited=$((waited + 5))
  done
  echo "TimedOut"
}

# Each node of a workflow that did not succeed or skip, and why, from Argo's status.
failed_nodes() {
  kubectl -n "$NS" get workflow "$1" -o json \
    | jq -r '.status.nodes // {} | .[] | select(.type == "Pod" and (.phase | IN("Succeeded", "Skipped", "Omitted") | not))
             | "      \(.displayName): \(.phase): \(.message // "")"'
}

node_phase() {
  kubectl -n "$NS" get workflow "$1" -o json \
    | jq -r --arg n "$2" '[.status.nodes // {} | .[] | select(.displayName == $n)][0].phase // "absent"'
}

# The remote's refs: the corpus's, or the named one's.
refs() { on_remote git -c safe.directory='*' -C "/srv/git/${1:-$CORPUS}.git" for-each-ref --format='%(refname) %(objectname)'; }

# ── the first run: admitted, lands, proposes ──

log "run 1: admitted on a corpus nothing has run in"
wf=$(submit)
phase=$(await "$wf")
if [ "$phase" = Succeeded ]; then
  pass "$wf succeeded"
else
  fail "$wf ended $phase"
  failed_nodes "$wf"
fi
admit=$(node_phase "$wf" admit)
if [ "$admit" = Succeeded ]; then pass "admit ran"; else fail "admit did not succeed: $admit"; fi

# Argo's record of the run holds a log artifact for every pod, so the UI can show each one.
unarchived=$(kubectl -n "$NS" get workflow "$wf" -o json \
  | jq -r '.status.nodes // {} | .[] | select(.type == "Pod" and ([.outputs.artifacts[]? | select(.name == "main-logs")] | length) == 0) | .displayName')
if [ -z "$unarchived" ]; then pass "every pod's log was archived"; else fail "no archived log for: $unarchived"; fi

MAIN=$(rgit rev-parse refs/heads/main)
if [ "$MAIN" != "$SEED" ]; then
  pass "main moved: $SEED -> $MAIN"
else
  fail "main did not move from the seed"
fi

# Every operational commit carries its receipt, and every manifest step that computes landed one.
computes=0
while read -r sha subject; do
  [ -n "$sha" ] || continue
  case "$subject" in compute:*) ;; *) continue ;; esac
  computes=$((computes + 1))
  receipts=$(rgit diff-tree --no-commit-id --name-only -r "$sha" | grep -c '^\.yidam/runs/.*\.yml$' || true)
  if [ "$receipts" -ge 1 ]; then
    pass "$sha '$subject' carries a receipt"
  else
    fail "$sha '$subject' carries no receipt under .yidam/runs/"
  fi
  committer=$(rgit log -1 --format='%an / %cn' "$sha")
  [ "$committer" = "yidam run / yidam cluster" ] || fail "$sha was authored/committed as '$committer'"
done < <(rgit log --format='%H %s' "$SEED..refs/heads/main" 2>/dev/null || true)
if [ "$computes" -ge 2 ]; then
  pass "$computes compute: commits on main"
else
  fail "expected compute: commits from travel-tier and travel-tier-typed on main, found $computes"
fi
for step in travel-tier travel-tier-typed; do
  if rgit cat-file -e "refs/heads/main:.yidam/runs/$step.yml" 2>/dev/null; then
    pass "main holds $step's receipt"
  else
    fail "main holds no receipt for $step"
  fi
done

# The epistemic step proposed, and main does not hold it.
proposals=$(rgit for-each-ref --format='%(refname:short)' refs/heads/propose/)
count=$(printf '%s' "$proposals" | grep -c . || true)
if [ "$count" = 1 ]; then
  proposal=$proposals
  tip=$(rgit rev-parse "refs/heads/$proposal")
  subject=$(rgit log -1 --format=%s "$tip")
  case "$subject" in
    establish:*) pass "$proposal holds '$subject'" ;;
    *) fail "$proposal's tip is '$subject', not an establish: commit" ;;
  esac
  if rgit cat-file -e "$tip:.yidam/runs/disclosure-envelope.yml" 2>/dev/null; then
    pass "the proposal carries disclosure-envelope's receipt"
  else
    fail "the proposal carries no receipt for disclosure-envelope"
  fi
  if rgit merge-base --is-ancestor "$tip" refs/heads/main 2>/dev/null; then
    fail "main contains the proposed commit $tip"
  else
    pass "main does not contain the proposal"
  fi
  if rgit merge-base --is-ancestor "$tip~1" refs/heads/main 2>/dev/null; then
    pass "the proposal sits on a commit main holds"
  else
    fail "the proposal's parent is not on main"
  fi
else
  fail "expected one propose/* branch, found $count: $proposals"
fi
if [ "$(rgit log --format=%s "$SEED..refs/heads/main" | grep -c '^establish:')" -gt 0 ]; then
  fail "an establish: commit landed on main"
else
  pass "no establish: commit on main"
fi

# ── the second run: nothing is owed ──

log "run 2: submitted again, owes nothing"
before=$(refs)
wf=$(submit)
phase=$(await "$wf")
if [ "$phase" = Succeeded ]; then
  pass "$wf succeeded"
else
  fail "$wf ended $phase"
  failed_nodes "$wf"
fi
admit=$(node_phase "$wf" admit)
if [ "$admit" = Succeeded ]; then pass "admit ran"; else fail "admit did not succeed: $admit"; fi
pin=$(node_phase "$wf" pin)
case "$pin" in
  Skipped | Omitted | absent) pass "pin did not run ($pin): the run was not admitted" ;;
  *) fail "pin ran ($pin): the second submission was admitted" ;;
esac
after=$(refs)
if [ "$before" = "$after" ]; then
  pass "no ref on the remote moved"
else
  fail "the remote's refs moved:"
  diff <(echo "$before") <(echo "$after") || true
fi

# ── the write key, from the wrong pod ──
#
# The egress policy is what stops a write key that reached a step pod from pushing. Each probe
# is a pod labelled as one of the workflow's kinds, mounting a key, pushing a commit to a ref of
# its own. Its exit code says how far it got: 10 if it could not open a connection to the
# remote, 20 if it connected and the push was refused, 0 if the push landed.

probe() {
  local name=$1 egress=$2 key=$3
  kubectl -n "$NS" apply -f - >/dev/null <<EOF
apiVersion: v1
kind: Pod
metadata:
  name: $name
  labels:
    yidam.dev/corpus: "$CORPUS"
    yidam.dev/egress: "$egress"
spec:
  restartPolicy: Never
  automountServiceAccountToken: false
  securityContext:
    runAsNonRoot: true
    runAsUser: 1000
    runAsGroup: 1000
    fsGroup: 1000
    seccompProfile:
      type: RuntimeDefault
  volumes:
    - name: key
      secret:
        secretName: yidam-$CORPUS-$key
        defaultMode: 256
    - name: scratch
      emptyDir: {}
    - name: home
      emptyDir: {}
  containers:
    - name: probe
      image: $IMAGE
      command: ["bash", "-c"]
      args:
        - |
          timeout 15 bash -c 'exec 3<>/dev/tcp/$GIT_HOST/22' || exit 10
          git init -q /tmp/yidam/probe && cd /tmp/yidam/probe || exit 1
          git -c user.name=probe -c user.email=probe@yidam.test commit -q --allow-empty -m probe || exit 1
          git push -q "$REMOTE" HEAD:refs/e2e/$name || exit 20
      env:
        - name: HOME
          value: /home/yidam
        - name: TMPDIR
          value: /tmp/yidam
        - name: GIT_SSH_COMMAND
          value: "ssh -i /etc/yidam/git/key -o UserKnownHostsFile=/etc/yidam/git/known_hosts -o IdentitiesOnly=yes -o ConnectTimeout=15"
      securityContext:
        allowPrivilegeEscalation: false
        readOnlyRootFilesystem: true
        capabilities:
          drop: ["ALL"]
      volumeMounts:
        - name: key
          mountPath: /etc/yidam/git
          readOnly: true
        - name: scratch
          mountPath: /tmp/yidam
        - name: home
          mountPath: /home/yidam
EOF
  # Either end, since `kubectl wait` takes one: most probes are meant to fail.
  local phase deadline=$((SECONDS + 120))
  while [ "$SECONDS" -lt "$deadline" ]; do
    phase=$(kubectl -n "$NS" get pod "$name" -o jsonpath='{.status.phase}')
    case "$phase" in Succeeded | Failed) break ;; esac
    sleep 2
  done
  kubectl -n "$NS" get pod "$name" -o jsonpath='{.status.containerStatuses[0].state.terminated.exitCode}'
}

pushed() { rgit rev-parse -q --verify "refs/e2e/$1" >/dev/null 2>&1; }

log "probes: who can push with which key"
code=$(probe step-with-write-key vault git-write)
if [ "$code" = 10 ] && ! pushed step-with-write-key; then
  pass "a step pod holding the write key cannot reach the remote"
else
  fail "a step pod holding the write key exited '$code' (want 10, a connection that never opened); pushed: $(pushed step-with-write-key && echo yes || echo no)"
fi
code=$(probe land-with-write-key remote git-write)
if [ "$code" = 0 ] && pushed land-with-write-key; then
  pass "a land pod holding the write key pushes"
else
  fail "a land pod holding the write key exited '$code' (want 0, a push); pushed: $(pushed land-with-write-key && echo yes || echo no)"
fi
code=$(probe pin-with-read-key remote git-read)
if [ "$code" = 20 ] && ! pushed pin-with-read-key; then
  pass "a pin pod holding the read key reaches the remote and is refused"
else
  fail "a pin pod holding the read key exited '$code' (want 20, a refused push); pushed: $(pushed pin-with-read-key && echo yes || echo no)"
fi

# ── on push ───────────────────────────────────────────────────────────────────
#
# The runs above were submitted by hand. Here the remote submits them (#1235): its hook posts
# each pushed ref to the EventSource `--on-push webhook` generates, and the Sensor creates a run
# for a push to main. A person's push owes a run. The lander's pushes to main owe nothing, and
# each submits a run that `admit` turns away; its push to `propose/*` submits none.

log "installing Argo Events $ARGO_EVENTS_VERSION"
kubectl create namespace argo-events
kubectl apply -n argo-events --server-side \
  -f "https://github.com/argoproj/argo-events/releases/download/$ARGO_EVENTS_VERSION/install.yaml" >/dev/null
kubectl -n argo-events rollout status deployment/controller-manager --timeout=5m

# The bus the EventSource publishes to and the Sensor reads, in the corpus's namespace and so
# under `restricted`. One server: the stream's replicas follow it.
kubectl -n "$NS" apply -f - <<EOF
apiVersion: argoproj.io/v1alpha1
kind: EventBus
metadata:
  name: default
spec:
  jetstream:
    version: "$NATS_VERSION"
    replicas: 1
    streamConfig: |
      replicas: 1
    securityContext:
      runAsNonRoot: true
      runAsUser: 1000
      runAsGroup: 1000
      fsGroup: 1000
      seccompProfile:
        type: RuntimeDefault
$(for t in containerTemplate reloaderContainerTemplate metricsContainerTemplate; do
  printf '    %s:\n      securityContext:\n        allowPrivilegeEscalation: false\n        capabilities:\n          drop: ["ALL"]\n' "$t"
done)
EOF
kubectl -n "$NS" wait --for=condition=Deployed eventbus/default --timeout=5m
# What Argo Events' controller makes from an object, once it has made it.
rolled_out() {
  local kind=$1 selector=$2 deadline=$((SECONDS + 120))
  until [ -n "$(kubectl -n "$NS" get "$kind" -l "$selector" -o name)" ]; do
    [ "$SECONDS" -lt "$deadline" ] || die "no $kind labelled $selector was created"
    sleep 2
  done
  kubectl -n "$NS" rollout status "$kind" -l "$selector" --timeout=5m
}
rolled_out statefulset eventbus-name=default

on_push="$WORK/cluster/overlays/$CORPUS-on-push"
yidam cluster workflow --on-push webhook --image "$IMAGE" --remote "$REMOTE" --vault-url "$VAULT_URL" \
  >"$on_push/$CORPUS.onpush.yml"
cp "$on_push/$CORPUS.onpush.yml" "$ARTIFACTS/"
mkdir -p "$on_push/objects/secrets"
TOKEN=$(openssl rand -hex 32)
printf '%s' "$TOKEN" >"$on_push/objects/secrets/webhook.secret"
kubectl apply -k "$on_push" -n "$NS"
rolled_out deployment eventsource-name="yidam-$CORPUS"
rolled_out deployment sensor-name="yidam-$CORPUS"
# A Ready Sensor is not yet a listening one: it subscribes to the bus once it is leader, and a
# new subscription gets only what is published after it. A push before then is published to no
# one (#1235's first CI run lost it by a third of a second). Argo Events reports the
# subscription only in the Sensor's log, so this waits on that line. It is a wait, not a check.
deadline=$((SECONDS + 120))
# A count, not `grep -q`: under pipefail, kubectl killed by a grep that stopped reading fails it.
until [ "$(kubectl -n "$NS" logs -l sensor-name="yidam-$CORPUS" --tail=-1 | grep -c 'Subscribing to subject')" -gt 0 ]; do
  [ "$SECONDS" -lt "$deadline" ] || die "the Sensor never subscribed to the event bus"
  sleep 2
done

# The remote's half: a post-receive hook posting each updated ref, as a git host's webhook does.
# It logs every post and its outcome, so a red run can tell an unsent push from an unrun one.
case "$CNI" in
  calico) HOOK_URL="http://yidam-$CORPUS-eventsource-svc.$NS.svc.cluster.local:12000/push" ;;
  cilium)
    # Outside the cluster, the remote reaches the EventSource as a git host would: through a
    # port on the node. The NodePort service takes the generated service's selector.
    deadline=$((SECONDS + 120))
    until kubectl -n "$NS" get service "yidam-$CORPUS-eventsource-svc" >/dev/null 2>&1; do
      [ "$SECONDS" -lt "$deadline" ] || die "the EventSource's service was never created"
      sleep 2
    done
    kubectl -n "$NS" expose service "yidam-$CORPUS-eventsource-svc" --name "yidam-e2e-hook" \
      --type NodePort --port 12000 --target-port 12000 >/dev/null
    NODE_PORT=$(kubectl -n "$NS" get service yidam-e2e-hook -o jsonpath='{.spec.ports[0].nodePort}')
    NODE_IP=$(docker inspect -f '{{(index .NetworkSettings.Networks "kind").IPAddress}}' "$CLUSTER-control-plane")
    [ -n "$NODE_PORT" ] && [ -n "$NODE_IP" ] || die "could not place the EventSource's node port"
    HOOK_URL="http://$NODE_IP:$NODE_PORT/push"
    ;;
esac
on_remote -i sh -c "
  cat >/srv/git/$CORPUS.git/hooks/post-receive &&
  chmod 755 /srv/git/$CORPUS.git/hooks/post-receive &&
  : >/tmp/hook.log && chown git:git /tmp/hook.log" <<EOF
#!/bin/sh
while read -r old new ref; do
  if wget -q -O /dev/null -T 10 --header 'Authorization: Bearer $TOKEN' \\
    --header 'Content-Type: application/json' --post-data "{\"ref\":\"\$ref\"}" '$HOOK_URL'; then
    echo "sent \$ref" >>/tmp/hook.log
  else
    echo "failed \$ref" >>/tmp/hook.log
  fi
done
EOF

# A person's push to main: one corpus file changed, which every corpus-reading step reads.
log "on push: a person pushes to main"
existing=$(kubectl -n "$NS" get workflows -l "yidam.dev/corpus=$CORPUS" -o name | sort)
on_remote su git -c "
  set -e
  rm -rf /tmp/human && git clone -q -b main /srv/git/$CORPUS.git /tmp/human && cd /tmp/human
  printf '\n# Edited by a person, to make a run owed.\n' >>.yidam/corpus/concept.ont.yml
  git -c user.name=Person -c user.email=person@yidam.test commit -qam 'chore: a person edits the corpus'
  git push -q origin HEAD:main"
HUMAN=$(rgit rev-parse refs/heads/main)

# The runs that push brought, and those the lander's pushes brought after it.
pushed_runs() {
  comm -13 <(echo "$existing") <(kubectl -n "$NS" get workflows -l "yidam.dev/corpus=$CORPUS" -o name | sort) \
    | sed 's|^workflow[^/]*/||' | grep . || true
}
deadline=$((SECONDS + 120))
while [ -z "$(pushed_runs)" ] && [ "$SECONDS" -lt "$deadline" ]; do sleep 2; done
first=$(pushed_runs | head -1)
if [ -z "$first" ]; then
  fail "no run was created for the push to main"
else
  # Every run on push, in the order the mutex lets them through, until none is left running.
  # Then a wait as long as the controller takes to start one, in case a push's run is late.
  for settle in 1 2; do
    for wf in $(pushed_runs); do await "$wf" >/dev/null; done
    [ "$settle" = 2 ] || sleep 60
  done
  lands=$(rgit rev-list --count "$HUMAN..refs/heads/main")
  admitted=0
  turned_away=0
  for wf in $(pushed_runs); do
    phase=$(kubectl -n "$NS" get workflow "$wf" -o jsonpath='{.status.phase}')
    [ "$phase" = Succeeded ] || {
      fail "$wf ended $phase"
      failed_nodes "$wf"
    }
    case "$(node_phase "$wf" pin)" in
      Succeeded) admitted=$((admitted + 1)) ;;
      *) turned_away=$((turned_away + 1)) ;;
    esac
  done
  if [ "$admitted" = 1 ]; then
    pass "the person's push brought one admitted run"
  else
    fail "the push to main brought $admitted admitted runs, not 1"
  fi
  if [ "$lands" -ge 1 ]; then
    pass "the admitted run landed $lands commit(s) on main"
  else
    fail "the admitted run landed nothing on main, so no push of the lander's was tested"
  fi
  if [ "$turned_away" = "$lands" ]; then
    pass "each of the lander's $lands push(es) to main brought one run, and admit turned it away"
  else
    fail "the lander pushed to main $lands time(s) and $turned_away run(s) were turned away"
  fi
  # The hook posted the proposal as well, and the Sensor's filter, not a missing post, is why
  # no run came of it.
  if on_remote grep -q '^sent refs/heads/propose/' /tmp/hook.log; then
    pass "the lander's push to propose/* was posted and brought no run"
  else
    fail "the hook posted no push to propose/*"
  fi
fi
on_remote cat /tmp/hook.log >"$ARTIFACTS/hook.log" || true

# ── two landers, one pin ──────────────────────────────────────────────────────
#
# The generated run lands one step at a time, each on the last one's landing. Here two steps
# step from the same pin and land in turn, as two landers racing would (#2143). travel-tier
# lands first and rewrites `.yidam/computed/travel-tier.yml`, which disclosure-envelope reads,
# so disclosure-envelope's landing is refused: it computed from a file that has since moved.
# A later run's retry lands it on what travel-tier left. The hook is removed first, so a push
# here brings no run of its own.

log "two landers: travel-tier and disclosure-envelope from one pin"
on_remote rm -f "/srv/git/$CORPUS.git/hooks/post-receive"

# The person's push that makes both owed: travel-tier's script says something new in its
# output's header, and disclosure-envelope computes again and no longer waits on travel-tier.
mkdir -p "$WORK/edit/.yidam/capabilities"
awk '
  /^\[/ { inside = ($0 == "[capability.disclosure-envelope]") }
  inside && /^verb *= *"establish"/ { sub(/"establish"/, "\"compute\""); n++ }
  inside && /^after *= *\["travel-tier"\]/ { n++; next }
  { print }
  END { exit n != 2 }
' "$WORK/$CORPUS/.yidam/capabilities.toml" >"$WORK/edit/.yidam/capabilities.toml" \
  || die "disclosure-envelope's verb and after were not both found in the manifest"
sed 's/edit the corpus, not this file\./edit the corpus or the calculator, not this file./' \
  "$WORK/$CORPUS/.yidam/capabilities/travel-tier.sh" >"$WORK/edit/.yidam/capabilities/travel-tier.sh"
if cmp -s "$WORK/$CORPUS/.yidam/capabilities/travel-tier.sh" "$WORK/edit/.yidam/capabilities/travel-tier.sh"; then
  die "travel-tier.sh's header line was not found"
fi
case "$CNI" in
  calico) kubectl cp "$WORK/edit" "git-server/$GIT_POD:/tmp/edit" ;;
  cilium) docker cp "$WORK/edit" "$GIT_CONTAINER:/tmp/edit" ;;
esac
on_remote sh -c "chown -R git:git /tmp/edit && su git -c '
  set -e
  rm -rf /tmp/human && git clone -q -b main /srv/git/$CORPUS.git /tmp/human && cd /tmp/human
  cp -R /tmp/edit/. .
  git -c user.name=Person -c user.email=person@yidam.test commit -qam \"revise: travel-tier says what to edit, and nothing orders disclosure-envelope after it\"
  git push -q origin HEAD:main'"
REVISED=$(rgit rev-parse refs/heads/main)
pass "a person pushed $REVISED"

# The applied run, cut to a pin and two steps from it. Each lands as the generated run lands;
# disclosure-envelope's lander waits for travel-tier's, so which one is refused is fixed.
staged() {
  kubectl -n "$NS" get cronworkflow "yidam-$CORPUS" -o json \
    | jq --arg bundle "{{=jsonpath(tasks['pin'].outputs.parameters.output, '\$.bundle')}}" '
        def step($s): {name: "step-\($s)", template: "step", depends: "pin.Succeeded",
          arguments: {parameters: [{name: "step", value: $s}, {name: "bundle", value: $bundle}]}};
        def land($s; $depends): {name: "land-\($s)", template: "land", depends: $depends,
          arguments: {parameters: [{name: "step-output", value: "{{tasks.step-\($s).outputs.parameters.output}}"}]}};
        {apiVersion, kind: "Workflow",
         metadata: {generateName: "yidam-\(.metadata.labels["yidam.dev/corpus"])-two-landers-", labels: .metadata.labels},
         spec: .spec.workflowSpec}
        | if any(.spec.templates[]; .name == "run") then . else error("no run template") end
        | .spec.templates |= map(if .name == "run" then .dag.tasks = [
            {name: "pin", template: "pin"},
            step("travel-tier"), step("disclosure-envelope"),
            land("travel-tier"; "step-travel-tier.Succeeded"),
            land("disclosure-envelope"; "land-travel-tier.Succeeded && step-disclosure-envelope.Succeeded")
          ] else . end)' \
    | kubectl -n "$NS" create -f - -o jsonpath='{.metadata.name}'
}
wf=$(staged)
phase=$(await "$wf")
if [ "$phase" = Failed ]; then
  pass "$wf failed, as a run with a refused landing does"
else
  fail "$wf ended $phase, not Failed"
  failed_nodes "$wf"
fi
for node in pin step-travel-tier step-disclosure-envelope land-travel-tier; do
  got=$(node_phase "$wf" "$node")
  [ "$got" = Succeeded ] || fail "$node ended $got"
done
got=$(node_phase "$wf" land-disclosure-envelope)
if [ "$got" = Failed ]; then
  pass "land-disclosure-envelope was refused"
else
  fail "land-disclosure-envelope ended $got, not Failed"
fi
refusal=$(kubectl -n "$NS" get workflow "$wf" -o json \
  | jq -r '[.status.nodes // {} | .[] | select(.displayName == "land-disclosure-envelope")
            | .outputs.parameters[]? | select(.name == "output") | .value][0] // ""')
if printf '%s' "$refusal" | jq -e '(.refused // "") | contains("touched what it reads")' >/dev/null 2>&1; then
  pass "the refusal says why: $(printf '%s' "$refusal" | jq -r .refused | head -1)"
else
  fail "land-disclosure-envelope's record is not a refusal over what it reads: $refusal"
fi

# After the refusal: travel-tier's landing is main, on the person's push, and nothing of
# disclosure-envelope's is.
TIER=$(rgit rev-parse refs/heads/main)
if [ "$(rgit rev-parse "$TIER~1")" = "$REVISED" ] && rgit cat-file -e "$TIER:.yidam/runs/travel-tier.yml" 2>/dev/null; then
  pass "main is travel-tier's landing, on $REVISED"
else
  fail "main ($TIER) is not one travel-tier landing on $REVISED: $(rgit log --format='%h %s' "$REVISED..$TIER" | tr '\n' ';')"
fi
if [ "$(rgit diff-tree --no-commit-id --name-only -r "$REVISED..$TIER" | grep -c '^\.yidam/runs/disclosure-envelope\.yml$')" -gt 0 ]; then
  fail "a receipt for disclosure-envelope reached main"
else
  pass "no receipt for disclosure-envelope reached main"
fi

# The retry: the next run owes disclosure-envelope, not travel-tier, and lands it on travel-tier's
# landing. travel-support and travel-tier-typed read travel-tier's output too, and land with it.
log "two landers: the next run retries disclosure-envelope"
wf=$(submit)
phase=$(await "$wf")
if [ "$phase" = Succeeded ]; then
  pass "$wf succeeded"
else
  fail "$wf ended $phase"
  failed_nodes "$wf"
fi
owed=$(kubectl -n "$NS" get workflow "$wf" -o json \
  | jq -c '[.status.nodes // {} | .[] | select(.displayName == "admit") | .outputs.parameters[]? | select(.name == "output") | .value][0] // "{}" | fromjson | .stale // []')
if printf '%s' "$owed" | jq -e 'index("disclosure-envelope") != null and index("travel-tier") == null' >/dev/null; then
  pass "admit owed disclosure-envelope and not travel-tier: $owed"
else
  fail "admit's stale list is $owed"
fi
receipt=$(rgit log -1 --format=%H "$TIER..refs/heads/main" -- .yidam/runs/disclosure-envelope.yml)
if [ -n "$receipt" ]; then
  subject=$(rgit log -1 --format=%s "$receipt")
  case "$subject" in
    compute:*) pass "disclosure-envelope landed: $receipt '$subject'" ;;
    *) fail "disclosure-envelope's receipt came in '$subject', not a compute: commit" ;;
  esac
  input=$(rgit show "$receipt:.yidam/runs/disclosure-envelope.yml" | awk '/^input:/ { i = 1; next } i && /^  commit:/ { print $2; exit }')
  if [ -n "$input" ] && rgit merge-base --is-ancestor "$TIER" "$input" 2>/dev/null; then
    pass "its receipt's input $input holds travel-tier's landing"
  else
    fail "its receipt's input '$input' does not hold travel-tier's landing $TIER"
  fi
else
  fail "no commit after $TIER carries disclosure-envelope's receipt"
fi
wf=$(submit)
await "$wf" >/dev/null
pin=$(node_phase "$wf" pin)
case "$pin" in
  Skipped | Omitted | absent) pass "the run after the retry was not admitted ($pin)" ;;
  *) fail "the run after the retry was admitted ($pin)" ;;
esac

# ── a second corpus ───────────────────────────────────────────────────────────
#
# cloud-inventory, beside streamflow in the same namespace and on the same remote (#2143). Its
# overlay is streamflow's with the name changed, which is what a second corpus's overlay is: the
# prefix, the label and the two generated files. Its one calculator, placement, joins two hops
# of the graph, so a person re-attaching one instance to another account's network changes one
# answer, and the assertions read that answer. Streamflow's refs must not move while it runs.

FIRST=$CORPUS
first_refs=$(refs)
CORPUS=$SECOND
REMOTE=$(remote_for "$CORPUS")
log "a second corpus: $CORPUS"
overlay="$WORK/cluster/overlays/$CORPUS"
mkdir -p "$overlay/objects"
sed "s/$FIRST/$CORPUS/g" "$WORK/cluster/overlays/$FIRST/kustomization.yaml" >"$overlay/kustomization.yaml"
sed "s/$FIRST/$CORPUS/g" "$WORK/cluster/overlays/$FIRST/objects/kustomization.yaml" >"$overlay/objects/kustomization.yaml"
cp "$WORK/cluster/overlays/$FIRST/objects/serve.patch.yml" "$overlay/objects/"
if grep -q "$FIRST" "$overlay/kustomization.yaml" "$overlay/objects/kustomization.yaml"; then
  die "$CORPUS's overlay still names $FIRST"
fi
copy_example
push_seed
deploy_overlay

# placement's answer on main: for one instance, or the summary. Empty if main has none.
placement() { rgit show "refs/heads/main:.yidam/computed/placement.yml" 2>/dev/null || true; }
signal() {
  placement \
    | awk -v n="compute-instance/$1" -v f="$2:" '$1 == "-" && $2 == "node:" { inside = ($3 == n); next } inside && $1 == f { print $2; exit }'
}
crossing() {
  placement | awk '$1 == "crossing_accounts:" { print $2; exit }'
}

log "$CORPUS run 1: admitted, lands placement"
wf=$(submit)
phase=$(await "$wf")
if [ "$phase" = Succeeded ]; then
  pass "$wf succeeded"
else
  fail "$wf ended $phase"
  failed_nodes "$wf"
fi
placed=$(rgit log -1 --format=%H "$SEED..refs/heads/main" -- .yidam/runs/placement.yml)
if [ -n "$placed" ] && [ "$(rgit log -1 --format=%s "$placed" | cut -d: -f1)" = compute ]; then
  pass "placement landed with its receipt: $placed"
else
  fail "no compute: commit on main carries placement's receipt"
fi
got="$(signal api-host network_account) $(signal api-host crosses_account) $(crossing)"
if [ "$got" = "account/workloads-prod false 0" ]; then
  pass "api-host sits on its own account's network, and no instance crosses"
else
  fail "api-host's network account, crossing, and the count crossing are '$got', not 'account/workloads-prod false 0'"
fi

# A person moves api-host onto the platform account's network.
log "$CORPUS run 2: a person re-attaches api-host"
on_remote su git -c "
  set -e
  rm -rf /tmp/human && git clone -q -b main /srv/git/$CORPUS.git /tmp/human && cd /tmp/human
  f=.yidam/corpus/compute-instance/api-host.yml
  sed 's|target: ../network/workloads-main.yml|target: ../network/platform-default.yml|' \$f >\$f.new && mv \$f.new \$f
  grep -q 'target: ../network/platform-default.yml' \$f
  git -c user.name=Person -c user.email=person@yidam.test commit -qam 'revise: api-host moves to the platform network'
  git push -q origin HEAD:main"
MOVED=$(rgit rev-parse refs/heads/main)
wf=$(submit)
phase=$(await "$wf")
if [ "$phase" = Succeeded ] && [ "$(node_phase "$wf" pin)" = Succeeded ]; then
  pass "$wf was admitted and succeeded"
else
  fail "$wf ended $phase, pin $(node_phase "$wf" pin)"
  failed_nodes "$wf"
fi
if [ "$(rgit log --format=%s "$MOVED..refs/heads/main" | grep -c '^compute: placement')" -gt 0 ]; then
  pass "placement landed again on the person's push"
else
  fail "no compute: placement commit after $MOVED"
fi
got="$(signal api-host network_account) $(signal api-host crosses_account) $(signal build-runner crosses_account) $(crossing)"
if [ "$got" = "account/platform-prod true false 1" ]; then
  pass "api-host now crosses into account/platform-prod, build-runner does not, and one instance crosses"
else
  fail "after the move: '$got', not 'account/platform-prod true false 1'"
fi

log "$CORPUS run 3: owes nothing"
before=$(refs)
wf=$(submit)
await "$wf" >/dev/null
pin=$(node_phase "$wf" pin)
case "$pin" in
  Skipped | Omitted | absent) pass "pin did not run ($pin)" ;;
  *) fail "pin ran ($pin): a third submission was admitted" ;;
esac
[ "$before" = "$(refs)" ] || fail "$CORPUS's refs moved on a run that owed nothing"

if [ "$first_refs" = "$(refs "$FIRST")" ]; then
  pass "$FIRST's refs did not move while $CORPUS ran"
else
  fail "$FIRST's refs moved while $CORPUS ran"
fi

# ── verdict ───────────────────────────────────────────────────────────────────

if [ "$failures" -gt 0 ]; then
  log "$failures assertion(s) failed"
  exit 1
fi
log "cluster-e2e passed"
