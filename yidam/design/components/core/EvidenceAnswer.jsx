import React from 'react';

export function EvidenceAnswer({ label, children }) {
  return (
    <div className="ds-answer">
      <strong>{label}</strong>
      <div>{children}</div>
    </div>
  );
}
