Custom checkbox with an action-colour checked state. Manages its own hidden native input for accessibility.

```jsx
<Checkbox label="Notify reviewers" checked={notify} onChange={e => setNotify(e.target.checked)} />
<Checkbox label="Include generated files" checked={false} disabled />
```
