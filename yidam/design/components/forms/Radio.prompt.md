Single radio button. Group with shared `name` attribute. Inner dot takes the action colour when checked.

```jsx
<Radio name="role" value="Editor" label="Editor" checked={role === 'Editor'} onChange={() => setRole('Editor')} />
<Radio name="role" value="Viewer"    label="Viewer"    checked={role === 'Viewer'}    onChange={() => setRole('Viewer')} />
```
