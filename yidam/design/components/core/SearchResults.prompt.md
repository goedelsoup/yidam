Pass a short status or result count. Only `ready` displays children. Use `idle` before the first
request, `loading` while waiting, `empty` for no matches and `error` when the request fails.

```jsx
<SearchResults state={state} message={message} onRetry={retry}>
  {results}
</SearchResults>
```

The message is announced separately from the results. Retry is optional and only offered on error.
