Use a controlled value. For local filtering, omit `onSearch` and filter on each change.

```jsx
<SearchField label="Filter notes" value={query} onChange={setQuery} size="sm" />
<SearchField label="Search passages" value={query} onChange={edit}
  onSearch={search} busy={loading} />
```

With `onSearch`, the field owns a search form. Place it outside other forms. Enter and the
submit button send a trimmed, nonempty query. Busy searches keep the input editable.
Clear the previous selection on edit and ignore responses for superseded queries.
Use `hideLabel` only where surrounding text makes the purpose clear.
