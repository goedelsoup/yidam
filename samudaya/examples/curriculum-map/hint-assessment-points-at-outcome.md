---
kind: hint
---

# The edge runs from assessment to outcome, and the outcome says it must be reached

Consider an `assesses` relationship from assessment to outcome, and consider declaring it on
the outcome class, as an inbound edge, with the bound `one-or-more`.

The direction is the point. A declaration on the assessment says what an assessment links to,
and it cannot say anything about an outcome that no assessment has been written for, because
that outcome has no assessment to carry the declaration. Only the class being pointed at can
say that every instance of it must be pointed at. Stated there, the rule is a standing one, and
a new outcome added next term is held to it the day it is written.

Rather than a query somebody remembers to run, the absence is then reported by `lint`, as a
finding naming the outcome. That is the difference between a rule a corpus holds and a question
a person has to think to ask.
