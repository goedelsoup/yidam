A raised surface with a subtle border. Use a stack for related fields and a grid for fields that can sit side by side.

```jsx
<Card as="section" className="ds-stack">
  <div>
    <h2 className="ds-heading">Review request</h2>
    <p className="ds-description">Choose who can comment.</p>
  </div>
  <div className="ds-grid">
    <Input label="Reviewer" />
    <Select label="Access" options={['Comment', 'Edit']} />
  </div>
  <div className="ds-row ds-actions">
    <Button variant="ghost">Save draft</Button>
    <Button>Request review</Button>
  </div>
</Card>

<Card padding="sm" onClick={() => open(item)}>
  <strong>{item.title}</strong>
</Card>
```

**Interactive card:** pass `onClick` to enable hover state (border strengthens from `--border-ui` to `--border-strong`).

**No colored left-border accent.** No heavy shadows. Keep decoration minimal — the content is the signal.
