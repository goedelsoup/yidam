---
name: Step owners
description: Each step of one traversal and the concept that owns it.
type: dataset
location:
  - kind: file
    value: sources/step-owners.tsv
columns:
  - name: step
    type: string
    required: true
  - name: owner
    type: ref
    required: true
key: [step]
---

The second row names a concept the corpus does not hold.
