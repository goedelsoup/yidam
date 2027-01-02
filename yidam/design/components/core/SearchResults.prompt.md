Pass a short status or result count. Only `ready` displays children. Use `idle` before the first
request, `loading` while waiting, `empty` for no matches and `error` when the request fails.

```jsx
<SearchResults state={state} message={message} onRetry={retry}>
  {results}
</SearchResults>
```

The message is announced separately from the results. Retry is optional and only offered on error.

For an empty filtered list, pass `onClear` to reset just the filter and `clearLabel` to name
the action. Omit it if the field already has a clear button or the collection itself is empty.
Pass the field's `inputRef` as `returnFocusRef` for both clear and retry. Keep this target
mounted. Changing the result state alone never moves focus.
