import React from 'react';
import { Button } from '../../index.js';
import { Input } from './Input.jsx';

export function SearchField({
  label, hideLabel = false, id, value, onChange, onSearch, placeholder,
  busy = false, size = 'md', submitLabel = 'Search',
}) {
  const field = (
    <Input type="search" id={id} label={hideLabel ? undefined : label}
      aria-label={hideLabel ? label : undefined} placeholder={placeholder}
      value={value} onChange={event => onChange(event.target.value)} size={size} />
  );
  if (!onSearch) return field;

  const query = value.trim();
  function submit(event) {
    event.preventDefault();
    if (query && !busy) onSearch(query);
  }
  return (
    <form role="search" aria-label={label} className="ds-search" onSubmit={submit}>
      {field}
      <Button type="submit" size={size} disabled={busy || !query}>{submitLabel}</Button>
    </form>
  );
}
