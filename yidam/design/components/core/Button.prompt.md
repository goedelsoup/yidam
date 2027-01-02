Action button. Renders a `<button>`, or an `<a>` when it has an `href`, with CSS hover and pressed states.

```jsx
<Button variant="primary" size="md">Save changes</Button>
<Button variant="ghost" size="sm" onClick={handleCancel}>Discard</Button>
<Button variant="danger" size="md" disabled>Delete file</Button>
<Button href="/start/">Get started</Button>
```

**Variants:** `primary` (action colour fill) · `ghost` (outlined) · `subtle` (transparent) · `danger` (red fill)

Minimum heights follow `--control-height-sm`, `--control-height-md` and `--control-height-lg` in the active layer.

**Notes:**
- Always pair a primary with no more than one ghost on the same surface
- Use `subtle` for toolbar icon-adjacent text actions
- Focus ring is native; do not suppress it
- Give it an `href` when the action goes to another page, and an `onClick` when it changes this one
- Load `tokens.css` for hover and pressed colours, including on static pages. Disabled controls keep their resting colours.

For a toggle, keep the label stable and pass a boolean `aria-pressed`. The caller owns the value.
An inset edge stays visible while the toggle is on. Use a button for this interaction and omit `href`.

```jsx
<Button size="sm" variant="ghost" aria-pressed={bold} onClick={() => setBold(!bold)}>Bold</Button>
```
