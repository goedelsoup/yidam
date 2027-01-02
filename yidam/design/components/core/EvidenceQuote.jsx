import React from 'react';

export function EvidenceQuote({ children, className = '' }) {
  return <blockquote className={`ds-quote ${className}`.trim()}>{children}</blockquote>;
}
