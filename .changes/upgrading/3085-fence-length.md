### A longer code fence shows a shorter one

**Nothing to do (#3085).** It matters only where a code block opens with more than three
backticks or tildes.

A block of four backticks can show a block of three. The outer block ended at the inner fence, and
the rest of the example was read as prose. So `claims` and `status` counted a marker that was
only shown. `regen` could write into a block in the example. The link checks, `rename` and the
published page read the same text the same way.

A block now closes as it does in Markdown. The closing fence uses the character of the opening one.
It is at least as long, and has nothing after it. A backtick fence with another backtick later on
its line is a code span, and opens no block.

**What to look for.** A count can fall where an example was counted. A block no longer closes at a
fence with a language name after it. Outside a list, a block that nothing closes still runs to the
end of the text.
