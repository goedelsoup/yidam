import React, { useId } from 'react';
import { StandingMarker } from './StandingMarker.jsx';

// Match literal text in the display only. Always return the original record.
function highlight(text, pattern) {
  if (!pattern) return text;
  return text.split(pattern).map((part, i) =>
    i % 2 ? <mark key={i} className="ds-match">{part}</mark> : part);
}

export function PassagePicker({ label, passages, selectedId, onSelect, match }) {
  const name = useId();
  if (!passages.length) return null;
  const pattern = match ? new RegExp('(' + match.replace(/[.*+?^${}()|[\]\\]/g, '\\$&') + ')', 'iu') : null;
  return (
    <fieldset className="ds-passages">
      <legend>{label}</legend>
      {passages.map(passage => {
        const { id, node, quote, source, standing } = passage;
        const selected = selectedId === id;
        return (
          <label key={id} className={selected ? 'ds-passage ds-selected' : 'ds-passage'}>
            <input type="radio" name={name} value={id} checked={selected}
              onChange={() => onSelect(passage)} />
            <span className="ds-passage-body">
              <span className="ds-row"><strong>{highlight(node, pattern)}</strong><StandingMarker standing={standing} /></span>
              <span className="ds-passage-text">{highlight(quote, pattern)}</span>
              {source && <span className="ds-passage-source">{highlight(source, pattern)}</span>}
            </span>
          </label>
        );
      })}
    </fieldset>
  );
}
