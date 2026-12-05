### The SDKs read the step contract

**`yidam-core` 0.20.0 and the Python and TypeScript SDKs 0.16.0 add a `step` module (#2266).**
`read_step_contract` reads the names `yidam run` hands a step, through a lookup you pass.
It refuses a missing name in the calculator kit's words.

**What changes for you: nothing, unless you launch or inspect steps from your own code.**
A calculator still reads the contract through the prelude kit, which it lists in `reads`.
The Python kit now treats only Unicode `White_Space` as blank, as the Rust kit does.
