### The Antigravity plugin's brief needs cli/v0.37.0

**Upgrade `yidam` if you use the Antigravity plugin (#2782).** Its hook now runs `yidam hook
session-start --unless-wired`. An older binary refuses that flag. The hook then answers `{}`,
and a new conversation starts with no brief.

The hook could hand out the brief twice. It missed a repository's own hook for some events. The
binary now reads the event and decides.
