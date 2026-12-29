### A private dependency is installed with a token

`yidam tonpa add`, `install` and `update` had no way to authenticate. A private dependency could
not be installed in CI.

Set `YIDAM_TONPA_TOKEN` to a token that can read the dependency. Nothing is written to a file.

- A `url` dependency is asked with the token as a bearer.
- An `org/repo` dependency is read through the GitHub API when a token is set.
- A pinned path with an `https://` remote hands the token to git for that host.

The token is never sent to a host a request redirects to. `YIDAM_TONPA_TOKEN_<NAME>` gives one
dependency its own token. See [private dependencies](sharing-derivations.md#private-dependencies).

In CI, add a repository secret named `YIDAM_TONPA_TOKEN`. The scaffolded `ci.yml` passes it to
the install step. Take the new workflow with `mise run yidam-vendor-update`.

A failed fetch that answers 401, 403 or 404 now names the variable on a second line.
