Wrap one focusable element that forwards `aria-describedby`. The hint joins any existing
description. Give the trigger its own accessible name and keep the hint short and noninteractive.

```jsx
<Tooltip content="Files this one links to">
  <button type="button">4 links</button>
</Tooltip>
<Tooltip content="Ctrl B" position="right" delay={200}>
  <Button variant="ghost" aria-pressed={bold} onClick={toggleBold}>Bold</Button>
</Tooltip>
```

Load `tokens.css` for hover and keyboard focus. The pointer can move onto the hint.
With React mounted, Escape dismisses it without moving focus or closing a surrounding dialog.
