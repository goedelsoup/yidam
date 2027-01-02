import React, { useId } from 'react';
import { StandingMarker } from './StandingMarker.jsx';
import { MatchText } from './MatchText.jsx';

export function PassagePicker({ label, passages, selectedId, selectedRef, onSelect, match }) {
  const name = useId();
  if (!passages.length) return null;
  return (
    <fieldset className="ds-passages">
      <legend>{label}</legend>
      {passages.map(passage => {
        const { id, node, quote, source, standing } = passage;
        const selected = selectedId === id;
        return (
          <label key={id} className={selected ? 'ds-passage ds-selected' : 'ds-passage'}>
            <input ref={selected ? selectedRef : undefined} type="radio" name={name} value={id} checked={selected}
              onChange={() => onSelect(passage)} />
            <span className="ds-passage-body">
              <span className="ds-row"><strong><MatchText text={node} query={match} /></strong><StandingMarker standing={standing} /></span>
              <span className="ds-passage-text"><MatchText text={quote} query={match} /></span>
              {source && <span className="ds-passage-source"><MatchText text={source} query={match} /></span>}
            </span>
          </label>
        );
      })}
    </fieldset>
  );
}
