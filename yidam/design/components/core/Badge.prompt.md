Small semantic label for status, category, or epistemic state.

```jsx
<Badge variant="gold">genesis</Badge>
<Badge variant="rigpa" dot>rigpa/first-synthesis</Badge>
<Badge variant="verified">verified</Badge>
<Badge variant="open" size="sm">open question</Badge>
```

**Variants:** `default` · `gold` · `rigpa` · `ma` · `verified` · `inference` · `open` · `inverse`. `tone-1` and `tone-2` are the parent's names for `gold` and `rigpa`, and look the same.

**Note:** For inline epistemic annotation within prose, prefer `ClaimMarker` (monospace font, bracket format). `Badge` is for UI metadata labels — status indicators, branch types, counts.
