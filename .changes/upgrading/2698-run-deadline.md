### `yidam run` kills a step that runs longer than ten minutes

**This affects a corpus with a step that runs longer than ten minutes (#2698).** A step's
process now has a deadline. Past it, `yidam run` kills the process and every process it started.
The run fails with exit code 2, and nothing is committed for that step. Before, a step ran for as
long as it liked, and one that never exited held the run forever.

The deadline is ten minutes unless the capability declares another. It applies to an argv step.
A typed calculator has its call budget instead.

**What to do.** Declare how long a slow step may run, in `.yidam/capabilities.toml`:

```toml
[capability.fetch-archive]
deadline_seconds = 7200
```

A step that starts a job in the background and exits is also affected. The job is killed at the
deadline if it still holds the step's output open. Close the job's output, or wait for it.

On a cluster nothing changes unless a capability declares `deadline_seconds`. The pod's own
deadline still bounds each step there. On Windows only the step's own process is killed.

A local `yidam run` executes the corpus's code as you. The deadline stops a step that hangs, and
it is not a sandbox. For a corpus you did not write, use [a cluster run](cluster-runs.md).
[The `run` section](cli-reference.md#run-is-a-plan-and-only-an-operational-commit-advances-your-branch)
has the detail.
