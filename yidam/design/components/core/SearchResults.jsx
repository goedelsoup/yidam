import React from 'react';
import { Button } from './Button.jsx';

export function SearchResults({ state, message, onRetry, children }) {
  const error = state === 'error';
  return (
    <div className="ds-results">
      <div className="ds-row ds-results-message">
        <span role="status" aria-atomic="true">{!error && message}</span>
        {error && <span role="alert">{message}</span>}
        {error && onRetry && <Button size="sm" variant="ghost" onClick={onRetry}>Try again</Button>}
      </div>
      {state === 'ready' && children}
    </div>
  );
}
