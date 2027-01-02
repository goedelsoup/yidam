Summary card for a single corpus node. Title uses `--font-display`, excerpt uses `--font-serif`. Place related cards in a `ds-grid` to align edge counts across a row. Long paths wrap, and excerpts stop at three lines. Interactive when `onClick` is supplied.

```jsx
<NodeCard
  path=".yidam/corpus/hydrology/watershed-boundaries.md"
  title="Watershed boundaries"
  excerpt="The study watershed is bounded by the Continental Divide to the north and the state line to the south, encompassing 2,400 km²."
  outgoing={4} incoming={7}
  lineCount={18} lastModified="2 days ago"
  markers={['verified']}
  onClick={() => navigate(node.path)}
/>

<NodeCard
  path=".yidam/corpus/hydrology/?"
  title="What drives sediment transport seasonality?"
  markers={['open']}
  outgoing={2} incoming={1}
  isOpenQuestion
/>
```

Pass the filter as `match` to mark literal occurrences in the path, title and excerpt.
Keep claim markers independent of the search.
