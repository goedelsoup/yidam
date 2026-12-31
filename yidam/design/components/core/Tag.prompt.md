Removable label chip for editable collections. Pill-shaped; renders an × remove button when `onRemove` is provided.

```jsx
<Tag onRemove={() => removeClass('watershed')}>watershed</Tag>
<Tag variant="rigpa" onRemove={() => {}}>rigpa/first-synthesis</Tag>
<Tag variant="gold">axiom</Tag>
```

**Variants:** `default` · `gold` · `rigpa` · `ma`. `tone-1` and `tone-2` are the parent's names for `gold` and `rigpa`, and look the same.

**When to use Tag vs Badge:** Tag is for user-editable lists (remove action available). Badge is for read-only metadata labels.
