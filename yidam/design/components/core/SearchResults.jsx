import React from 'react';
import { Button } from './Button.jsx';

export function SearchResults({
  state, message, onRetry, onClear, clearLabel = 'Clear search', returnFocusRef, children,
}) {
  const error = state === 'error';
  function recover(action) {
    returnFocusRef?.current?.focus();
    action();
  }
  return (
    <div className="ds-results">
      <div className="ds-row ds-results-message">
        <span role="status" aria-atomic="true">{!error && message}</span>
        {error && <span role="alert">{message}</span>}
        {error && onRetry && <Button size="sm" variant="ghost" onClick={() => recover(onRetry)}>Try again</Button>}
        {state === 'empty' && onClear && (
          <Button size="sm" variant="ghost" onClick={() => recover(onClear)}>{clearLabel}</Button>
        )}
      </div>
      {state === 'ready' && children}
    </div>
  );
}
