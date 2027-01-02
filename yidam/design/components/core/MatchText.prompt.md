Filter each field separately. Use the same query to mark every literal occurrence, preserving the
original spelling, punctuation and whitespace. A blank query leaves the text alone.

```jsx
const pattern = MatchText.pattern(query);
const rows = notes.filter(note => !pattern || pattern.test(note.title));
return rows.map(note => <a href={note.url} key={note.id}>
  <MatchText text={note.title} query={query} />
</a>);
```

Keep markup out of stored records and accessible names. For remote search, use the submitted
query for display and let the service decide which records qualify.
