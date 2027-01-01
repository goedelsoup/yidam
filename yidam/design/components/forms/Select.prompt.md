Styled native select. Pass options as strings or `{ value, label }` objects.

```jsx
<Select label="Role" value={role} onChange={e => setRole(e.target.value)}
  options={['Owner', 'Editor', 'Viewer']} />

<Select label="Branch" placeholder="Select a branch…"
  options={branches.map(b => ({ value: b, label: b }))} />
```

**Native select** is used intentionally: keyboard nav, screen readers, and form submission all work without custom JS. Style overrides are via appearance:none + custom chevron.

Use `size="sm"` beside small buttons in a compact row. The default is `md`.
Both sizes keep the native dropdown. Supply a visible label or an `aria-label`.
