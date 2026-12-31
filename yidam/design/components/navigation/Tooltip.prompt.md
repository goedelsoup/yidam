The tooltip appears after a delay on hover or keyboard focus. Load `tokens.css` and use a focusable trigger for keyboard access.

```jsx
<Tooltip content="Files this one links to">
  <button>→ 4</button>
</Tooltip>
<Tooltip content="alice, last seen today" position="right" delay={200}>
  <Avatar name="alice" size="xs" />
</Tooltip>
```
