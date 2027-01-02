Use native radio choices to compare exact passages. Start with no selection. Tab enters the group,
Space selects and the arrow keys change the selection. Keep confirmation separate.

```jsx
<PassagePicker label="Choose a passage" passages={matches}
  selectedId={candidate?.id ?? null} onSelect={setCandidate} />
```

Give each passage a stable unique ID. The callback receives the original record. Keep the source
locator and standing attached to that record. Never infer standing from selection or search rank.

Pass `match` to highlight literal text in the node name, quotation and source.
The words stay unchanged. A highlighted match can sit inside a selected row.

Pass an object ref as `selectedRef` to reach the checked radio. Focus it before clearing the
selection or disabling a confirmation button. If the result is gone, return to the search field.
