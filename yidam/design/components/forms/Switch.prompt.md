Toggle switch for binary settings. Action-colour track when on, `--border-ui-strong` when off.

```jsx
<Switch label="Include generated nodes" checked={includeGenerated} onChange={e => setIncludeGenerated(e.target.checked)} />
<Switch label="Strict mode" checked={false} disabled />
```
