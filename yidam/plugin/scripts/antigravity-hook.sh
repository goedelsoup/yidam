#!/bin/sh
# Antigravity's SessionStart hook for the plugin: hand a new conversation the brief.
#
# Antigravity runs a plugin's hook with the plugin folder as the working directory, writes a
# JSON object to stdin and parses stdout strictly. So this prints what `yidam hook` prints, or
# `{}`, and exits 0 whatever happens. The corpus is found by the binary, from the `cwd` and
# `workspacePaths` in that object.
#
# The binary is `YIDAM_BIN`, else `yidam` on PATH. Nothing inside the workspace is run, not
# even a pinned `.yidam/bin/`: an installed plugin fires in every folder that is opened. A
# repository that wants its pin wires its own hook with `yidam migrate scaffold`, in a file
# Antigravity asks the person to trust. Where that hook is present, this one stands down, so a
# conversation is not handed the brief twice.
set -u

nothing() {
    printf '{}\n'
    exit 0
}

input=$(cat)
flat=$(printf '%s' "$input" | tr '\n' ' ')
dir=$(printf '%s\n' "$flat" |
    sed -n 's/.*"cwd"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p')
[ -n "$dir" ] || dir=$(printf '%s\n' "$flat" |
    sed -n 's/.*"workspacePaths"[[:space:]]*:[[:space:]]*\[[[:space:]]*"\([^"]*\)".*/\1/p')

# Up from the agent's directory to the repository's top, looking for the repository's own hook.
while :; do
    case $dir in
        /*) ;;
        *) break ;;
    esac
    if grep -qs 'yidam hook session-start' "$dir/.agents/hooks.json"; then
        nothing
    fi
    if [ -e "$dir/.git" ] || [ "$dir" = / ]; then
        break
    fi
    dir=$(dirname "$dir")
done

# An absent binary, or one too old to take `--harness`, fails here and says nothing.
out=$(printf '%s' "$input" |
    "${YIDAM_BIN:-yidam}" hook session-start --harness antigravity 2>/dev/null) || nothing
case $out in
    '{'*) printf '%s\n' "$out" ;;
    *) nothing ;;
esac
