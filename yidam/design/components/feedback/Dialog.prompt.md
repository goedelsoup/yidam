Modal dialog. Renders `null` when `open` is false. Title uses `--font-display`. Backdrop blur on overlay.

```jsx
<Dialog open={open} onClose={() => setOpen(false)} title="Commit changes"
  footer={<><Button variant="ghost" onClick={() => setOpen(false)}>Cancel</Button><Button>Commit</Button></>}>
  <Textarea label="Commit message" rows={4} placeholder="What changed, and why?" />
</Dialog>
```

**Important:** manage `open` state externally. Dialog does not manage its own visibility.

While open it is a modal dialog: named by `title`, described by its body, closed by Escape (which calls `onClose`), and it keeps Tab inside itself. Focus moves to its first control on open and back to the opener on close. Pass `onClose`, or Escape has nothing to call.

Pass `initialFocusId` to put focus on a specific control when the dialog opens. Use a unique ID,
for example one from React’s `useId()`. A missing or unfocusable target falls back to the first control.

```jsx
<Dialog open={open} onClose={resume} title="Leave this page?" initialFocusId={keepId}
  footer={<Button id={keepId} onClick={resume}>Keep writing</Button>}>
  You have unsaved changes.
</Dialog>
```
