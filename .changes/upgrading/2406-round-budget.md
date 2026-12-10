### An unattended round run can be given a budget

Set `YIDAM_BUDGET_ROUNDS`, `YIDAM_BUDGET_MINUTES`, or both before starting an agent on the loop.
The session brief says what the run may spend.
Each `yidam cycle --record` then closes with the rounds and minutes used against it.
Nothing is enforced, and nothing changes for a run that sets neither.
See [the hooks](cli-reference.md#the-hooks-hand-a-session-the-loop).
