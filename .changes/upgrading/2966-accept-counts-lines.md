### `propose accept` tells a moved finding from a new one in two more cases

**A question on a file no longer makes `accept` refuse the question beside it (#2966).** A
`dead-line-citation` finding says how many lines the cited file has. A question adds lines to that
file, so the finding's words changed. `accept` took it for a new finding and refused both drafts.
It now follows a citation by the lines it names and the words it quotes. A question on a file that
cites itself is taken too.

**A new finding on the line that another one moved to is refused.** A draft could fix a finding on
line 9, move another one there, and add a third beside it. `accept` counted the fixed one against
the new one, and took the draft. It now refuses that draft, whether or not the baseline held the
fixed one.

**One swap is still taken.** A draft fixes the only finding on a line and puts another of the same
check on that line. If `accept` followed no other finding of the file to a new line, it takes the draft.
