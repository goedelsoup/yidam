import React from 'react';

function literalPattern(query) {
  const term = query.trim();
  return term ? new RegExp('(' + term.replace(/[.*+?^${}()|[\]\\]/g, '\\$&') + ')', 'iu') : null;
}

export function MatchText({ text, query = '' }) {
  const pattern = literalPattern(query);
  if (!pattern) return <>{text}</>;
  return <>{text.split(pattern).map((part, i) =>
    i % 2 ? <mark key={i} className="ds-match">{part}</mark> : part)}</>;
}

// The same non-global expression can test every field in a local list.
MatchText.pattern = literalPattern;
