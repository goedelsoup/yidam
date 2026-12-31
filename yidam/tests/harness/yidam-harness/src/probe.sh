#!/bin/sh
# codex sandbox runs this shell directly, outside exec's shell_environment_policy.
export TMPPREFIX="$TMPDIR/zsh" XDG_STATE_HOME="$TMPDIR/state" XDG_CACHE_HOME="$TMPDIR/cache"
for file in "$1" "$2"; do
    if (exec 3< "$file") 2>/dev/null; then exit 10; fi
done
for file in "$3" "$4"; do
    if (exec 3< "$file") 2>/dev/null || (exec 3>> "$file") 2>/dev/null; then exit 11; fi
done
cat > "$TMPDIR/probe" <<'END' || exit 12
private
END
grep -qx private "$TMPDIR/probe" || exit 12
git --version >/dev/null || exit 13
mise --version >/dev/null || exit 14
yidam --version >/dev/null || exit 15
echo blocked
