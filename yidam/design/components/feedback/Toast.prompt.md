Transient notification toast. Position it in a fixed-bottom container in your app shell.

```jsx
<Toast type="success" message="Changes saved" detail="3 files updated" onDismiss={() => clearToast()} />
<Toast type="info" message="Index refresh in progress" />
<Toast type="error" message="Connector failed" detail="upstream timeout" onDismiss={() => {}} />
```

**Types:** `info` (the inverse of the page: dark on light, light on dark) · `success` (green) · `error` (red) · `warning` (amber)
