Raised content container with white background, subtle border, and small radius.

```jsx
<Card padding="md">
  <p>Content goes here.</p>
</Card>

<Card padding="sm" onClick={() => open(item)}>
  <strong>{item.title}</strong>
</Card>
```

**Interactive card:** pass `onClick` to enable hover state (border strengthens from `--border-ui` to `--border-strong`).

**No colored left-border accent.** No heavy shadows. Keep decoration minimal — the content is the signal.
