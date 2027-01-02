import React from 'react';

export function EvidenceSource({ label, children, passage }) {
  return (
    <div className="ds-source">
      {label && <strong>{label}</strong>}
      <div>{children}</div>
      {passage || passage === 0 ? <blockquote>{passage}</blockquote> : null}
    </div>
  );
}
