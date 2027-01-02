import React from 'react';
import { EvidenceQuote } from './EvidenceQuote.jsx';

export function EvidenceRefusal({ label, node, children }) {
  return (
    <div className="ds-refusal">
      <strong>{label}</strong>
      {node && <div>{node}</div>}
      <EvidenceQuote>{children}</EvidenceQuote>
    </div>
  );
}
