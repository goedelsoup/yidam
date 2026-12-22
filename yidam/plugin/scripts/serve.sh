#!/bin/sh
# Find the `yidam` binary and `exec` `yidam serve --mcp`.
#
# `.mcp.json` could name the binary directly. It names this instead, because the one thing
# that must happen before the binary exists is saying so: the plugin installs from a
# marketplace and carries no binary, so a missing `yidam` is the ordinary first run. A bare
# `command: "yidam"` surfaces as a failed MCP server and no instruction; here it surfaces as
# the install line.
#
# Everything else this script used to check lives in `yidam serve --mcp` itself (#2230), so
# a client configured by hand gets it too:
#
#   - which corpus is served: `YIDAM_ROOT`, else the project's git toplevel, and the
#     refusal when neither holds a `.yidam/`, naming the variable where it was the cause;
#   - `YIDAM_SERVE_TOOLS`, read by the server as `--tools` (#2442).
#
# What stays is what needs a path the binary cannot give itself: `YIDAM_BIN`, and the local
# build in `.local/bin/` of the project the session opened. That build belongs to the
# project, not to a shared corpus `YIDAM_ROOT` names, so it is looked for at the project's
# git toplevel either way.
#
# Everything here writes to stderr. stdout carries JSON-RPC frames and a stray line on it
# corrupts the protocol. The environment reaches the server unchanged through `exec`.
set -eu

die() {
    printf '%s\n' "$@" >&2
    exit 1
}

if [ -n "${YIDAM_BIN:-}" ]; then
    bin=$YIDAM_BIN
    [ -x "$bin" ] || die "yidam: YIDAM_BIN is set to $bin, which is not an executable file."
elif bin=$(command -v yidam 2>/dev/null); then
    :
else
    project=$(git rev-parse --show-toplevel 2>/dev/null) || project=$PWD
    if [ -x "$project/.local/bin/yidam" ]; then
        bin=$project/.local/bin/yidam
    else
        die \
            "yidam: the \`yidam\` binary is not on PATH." \
            "  Install it:" \
            "    curl -fsSL https://raw.githubusercontent.com/goedelsoup/yidam/main/install.sh | sh" \
            "  Other channels — Homebrew, mise, cargo binstall — are in docs/installation.md." \
            "  Already installed somewhere else? Set YIDAM_BIN to its path."
    fi
fi

exec "$bin" serve --mcp "$@"
