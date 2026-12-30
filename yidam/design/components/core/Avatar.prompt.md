Avatar for a person or an agent. Human → circle. Agent → rounded square. Each has its own tint, from `--avatar-human-*` and `--avatar-agent-*`. The two carry equal visual weight on purpose.

```jsx
<Avatar name="alice" variant="human" size="md" />
<Avatar name="agent-01" variant="agent" size="sm" />
<Avatar name="alice chen" src="/avatars/alice.jpg" size="lg" />
```

**Initials logic:** "alice" → "AL" · "team/bob" → "TB" (split on `/`) · "alice chen" → "AC"

**Never use color alone to tell participants apart.** The shape (circle or rounded square) is the main difference.
