Tab navigation bar. `underline` variant uses an action-colour bottom-border indicator; `pill` variant renders a segmented-control style on a muted background.

```jsx
const tabs = [
  { id: 'files', label: 'Files', count: 24 },
  { id: 'reviews', label: 'Reviews', count: 8 },
  { id: 'history', label: 'History', count: 3 },
];
<Tabs tabs={tabs} activeTab="files" onChange={setTab} />
<Tabs tabs={tabs} activeTab="files" onChange={setTab} variant="pill" size="sm" />
```

**With content panel:**
```jsx
<Tabs tabs={tabs} activeTab={tab} onChange={setTab}>
  {tab === 'files' && <FileList />}
</Tabs>
```
