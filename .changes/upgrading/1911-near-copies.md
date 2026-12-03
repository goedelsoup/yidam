### Two nodes of one kind that cannot be told apart are now reported

**`label-shared` and `class-shape-shared` are new warnings (#1911).**

`label-shared` reports two instances of one class whose labels match.
It reports two classes whose labels match the same way.
Case and prose punctuation are folded; signs, digits, decimal points and a leading `?` are kept.
So `+0.02` and `−0.02` are two labels, and `ρ²` and `ρ` are two labels.
Instances of different classes are never compared, and a class is never compared with an instance.
A pair is not reported once either links the other.

`class-shape-shared` reports two classes that declare the same properties and the same edges.
A class declaring no properties is not compared.

**What changes for you: a corpus that slices one measure several ways under one label sees warnings.**
Each such instance gets one `label-shared` warning, naming its twins.
Warnings do not gate.
Put what tells them apart in the label, link the two if they are related, or merge them.
For `class-shape-shared`, declare the property or edge that differs, or merge the classes.

A corpus with no shared labels and no two classes of one shape sees no change.
