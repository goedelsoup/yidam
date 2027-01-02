import React, { useRef } from 'react';
import { Button } from '../../index.js';
import { Input } from './Input.jsx';

export function SearchField({
  label, hideLabel = false, id, value, onChange, onSearch, placeholder,
  busy = false, size = 'md', submitLabel = 'Search', clearLabel, inputRef,
}) {
  const localRef = useRef(null);
  const fieldRef = inputRef ?? localRef;
  function clear() {
    fieldRef.current?.focus();
    onChange('');
  }
  const field = (
    <Input type="search" id={id} label={hideLabel ? undefined : label}
      aria-label={hideLabel ? label : undefined} placeholder={placeholder}
      inputRef={fieldRef} className={clearLabel ? 'ds-search-input ds-clearable' : 'ds-search-input'}
      prefix={<svg aria-hidden="true" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5">
        <circle cx="6.5" cy="6.5" r="4.75" /><path d="m10 10 4 4" />
      </svg>}
      suffix={clearLabel && value && (
        <button type="button" className="ds-search-clear" aria-label={clearLabel} onClick={clear}>
          <svg aria-hidden="true" width="14" height="14" viewBox="0 0 14 14" stroke="currentColor" strokeWidth="1.5">
            <path d="m3 3 8 8M11 3l-8 8" />
          </svg>
        </button>
      )}
      value={value} onChange={event => onChange(event.target.value)} size={size} />
  );
  if (!onSearch) return field;

  const query = value.trim();
  function submit(event) {
    event.preventDefault();
    if (!query || busy) return;
    // The submit button may become disabled as soon as the request starts.
    fieldRef.current?.focus();
    onSearch(query);
  }
  return (
    <form role="search" aria-label={label} className="ds-search" onSubmit={submit}>
      {field}
      <Button type="submit" size={size} disabled={busy || !query}>{submitLabel}</Button>
    </form>
  );
}
