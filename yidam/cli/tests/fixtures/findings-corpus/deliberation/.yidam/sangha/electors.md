# Electors

| Name | Branch | Role | Kind | Model | Version | Config | Covers | Key |
|------|--------|------|------|-------|---------|--------|--------|-----|
| `cartographer` | `ma/cartographer` | Holds the traversal position; every resolution here reads its tip. | agent | `claude-opus-4-8` | `1` | `c0ffee1234` | the system prompt | — |
| `fingerprinted` | `ma/fingerprinted` | Binds a fingerprint where a key belongs. | agent | — | — | — | — | `SHA256:2bZ0n1f7mA9k3QxVwYtR8pLcE4uHsJdG6oNiKeBfT5M` |
| `absentee` | `ma/absentee` | Files a position and keeps no commitments file. | human | — | — | — | — | — |
| `misfiler` | `ma/misfiler` | Keeps a commitments file missing a section. | human | — | — | — | — | — |
| `forgetter` | `ma/forgetter` | Files a position its commitments do not name. | human | — | — | — | — | — |
| `vanisher` | `ma/vanisher` | Drops a held ground without withdrawing it. | human | — | — | — | — | — |
| `abstainer` | `ma/abstainer` | Took part in nothing and declares a baseline that does not exist. | human | — | — | — | — | — |
