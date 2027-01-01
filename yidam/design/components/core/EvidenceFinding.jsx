import React from 'react';

export function EvidenceFinding({ label, check, children }) {
  return (
    <div className="ds-finding">
      <strong>{label}</strong>
      <div>{children}</div>
      {check && <code>{check}</code>}
    </div>
  );
}
