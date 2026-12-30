### CI can mint its token for private dependencies from a GitHub App

The scaffolded `ci.yml` read a private dependency only with a token made by hand. It can now mint one
in each run. Nothing changes until you set the variable below.

1. Create a GitHub App with one repository permission, **Contents: Read-only**.
2. Install it on your private dependencies, and on nothing else.
3. Set the repository variable `YIDAM_TONPA_APP_CLIENT_ID` to the App's client ID.
4. Set the repository secret `YIDAM_TONPA_APP_KEY` to a private key generated for the App.
5. Take the new workflow with `mise run yidam-vendor-update`.

You can then delete the `YIDAM_TONPA_TOKEN` secret, unless a dependency belongs to another owner.
The minted token covers one owner's repositories, and `YIDAM_TONPA_TOKEN` is not read beside it.

The App's key does not expire. Anyone who can push a workflow to the repository can use it. See
[a token in CI](sharing-derivations.md#a-token-in-ci).
