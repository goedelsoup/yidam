#!/bin/sh
# Antigravity's SessionStart hook for the plugin: hand a new conversation the brief.
#
# Antigravity runs a plugin's hook with the plugin folder as the working directory, writes a
# JSON object to stdin and parses stdout strictly. So this prints what `yidam hook` prints, or
# `{}`, and exits 0 whatever happens. The binary reads that object: nothing here parses it.
# It finds the corpus from the object's `cwd` and `workspacePaths`.
#
# The binary is `YIDAM_BIN`, else `yidam` on PATH. Nothing inside the workspace is run, not
# even a pinned `.yidam/bin/`: an installed plugin fires in every folder that is opened. A
# repository that wants its pin wires its own hook with `yidam migrate scaffold`, in a file
# Antigravity asks the person to trust. Where that hook is present, this one stands down, so a
# conversation is not handed the brief twice.
set -u

nothing() {
    # Read the event to its end: where no binary did, the harness's write would fail.
    cat >/dev/null 2>&1
    printf '{}\n'
    exit 0
}

# An absent binary, or one too old to take `--unless-wired`, fails here and says nothing.
out=$("${YIDAM_BIN:-yidam}" hook session-start --harness antigravity --unless-wired 2>/dev/null) ||
    nothing
case $out in
    '{'*) printf '%s\n' "$out" ;;
    *) nothing ;;
esac
