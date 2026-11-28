---
name: Traversal steps
description: Each step of one traversal and the depth it reached.
type: dataset
location:
  - kind: file
    value: sources/traversal-steps.tsv
columns:
  - name: step
    type: string
    required: true
  - name: depth
    type: number
    required: true
key: [position]
---

The key names a column the declaration does not have.
