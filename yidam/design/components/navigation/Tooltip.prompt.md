Hover tooltip that appears after a delay. Wraps any element without changing its layout.

```jsx
<Tooltip content="Files this one links to">
  <button>→ 4</button>
</Tooltip>
<Tooltip content="alice, last seen today" position="right" delay={200}>
  <Avatar name="alice" size="xs" />
</Tooltip>
```
