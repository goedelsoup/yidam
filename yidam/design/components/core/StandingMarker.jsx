import React from 'react';

// Preserve unfamiliar terms as supplied text. Absence is not an open question.
export function StandingMarker({ standing }) {
  if (!standing) return null;
  const known = ['verified', 'inference', 'open'].includes(standing);
  return <span className="ds-standing" data-standing={known ? standing : undefined}>{standing}</span>;
}
