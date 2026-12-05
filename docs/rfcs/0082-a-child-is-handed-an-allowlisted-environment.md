# RFC-0082 — A step or elector is handed an allowlisted environment

- **Status:** Implemented
- **Track:** I65
- **Relates to:**
  - #2245, which this answers, and its epic #2236 (environment variables have no standard).
    The epic's first open decision chose a denylist now and an allowlist through an RFC.
  - #2237, the denylist. It removed the caller's credentials from a step's process. This RFC
    replaces it with a rule that covers those credentials and everything else.
  - RFC-0026 (the orchestrator layer). Its `reads` give a step exactly the files it declares.
    This RFC gives the environment the same shape.
  - RFC-0042 (the typed calculator arm), which runs in this process and is handed no
    environment at all.
- **Versioning layers touched:**
  - **CLI.** One manifest key, `pass_env`, on a capability and on an elector declaration. No
    command, flag or check.
  - **Reports, MCP contract, SDKs, parity, class schema, prelude.** None. The step contract
    variables are unchanged.
  - **The bump.** Breaking for a calculator that read an ambient variable. It gets an entry in
    `docs/upgrading.md`.
- **Downstream reference case:**
  - The shipped examples' calculators read only the contract variables and find `sh` and
    `python3` on `PATH`. They run unchanged.

## Summary

A step's or elector's process starts from a cleared environment. It is handed `PATH`, `HOME`,
`TMPDIR`, `LANG`, `LC_*`, `TZ` and `TERM` from the caller, then its contract. A declaration adds
names with `pass_env`. Nothing else reaches it.

## Problem

After #2237, a step no longer inherited the caller's credentials. It still inherited every
other variable in the caller's shell. A calculator could read `PYTHONPATH`, a proxy, a feature
flag or a vendor's endpoint, and compute a different answer for a different person. No receipt
records any of them.

The scratch input and output trees exist so that a step sees what it declares and nothing more.
An inherited environment was the one input left outside that rule. A denylist cannot close it,
because the set of variables that matter is open.

## Proposal

### 1. The base

`env::CHILD_BASE` names `PATH`, `HOME`, `TMPDIR`, `LANG`, `TZ` and `TERM`, and
`env::CHILD_BASE_PREFIXES` names `LC_`. These find an interpreter and run it the way a shell
would. None of them names data or a credential.

### 2. `pass_env`

A capability in `.yidam/capabilities.toml` may list more names:

```toml
[capability.placement]
kind     = "calculator"
run      = ["sh", ".yidam/capabilities/placement.sh"]
reads    = [".yidam/corpus/**"]
writes   = [".yidam/computed/**"]
verb     = "compute"
pass_env = ["AWS_PROFILE"]
```

An elector's `.yidam/sangha/dispatch/<name>.toml` takes the same key. There it is part of the
`Config` hash, because an elector handed a different key or endpoint is a different occupant.
An empty list is left out of the hash, so a seat registered before this change still agrees.

Each entry is a variable name, named once. A name the contract sets itself is refused, because
the process is handed this run's value. A typed calculator may not declare `pass_env`.

### 3. A declared credential is handed on

A name in `pass_env` reaches the child even when it is a credential, such as `AWS_PROFILE` or a
model provider's key. The committed declaration is the consent that the caller's shell alone
never gave. An undeclared credential never arrives, because nothing undeclared does.

### 4. One place enforces it

`process()` in `yidam/cli/src/cmd/run/exec.rs` clears the environment, adds the base and the
declared names, then sets the contract. `yidam run`, `yidam dispatch` and `yidam cluster step`
all spawn through it. A cluster step pod loads the vault secret as environment. That secret
reaches `yidam` in the pod and not the calculator, unless `pass_env` names it. The generated
Argo YAML is unchanged.

## Migration & compatibility

A calculator that read an ambient variable now sees it unset. The repair is to name it in
`pass_env`. A tool found through mise shims may need `MISE_*` names. The manifest is parsed with
unknown fields refused, so an older `yidam` rejects a manifest that declares `pass_env`. Every
runner must be upgraded before a corpus uses it.

## Alternatives considered

- **Keep the denylist.** It removes what is known to be secret and leaves every other input
  open. A new kind of credential would leak until someone added its prefix.
- **Refuse credentials in `pass_env`.** This keeps #2237's rule absolute. It also leaves a
  connector that reads a bucket, and an elector that calls a model, no way to run.
- **Record the environment in the receipt.** Values cannot be recorded, because some are
  secrets. Names alone are already in the declaration, which the manifest digest covers.

## Open questions

None.
