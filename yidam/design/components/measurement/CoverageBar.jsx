import React from 'react';
import { coverage } from './measurementText.js';

// The bar shows the whole population. Only measured items enter the percentage.
export function CoverageBar({ covered, uncovered, unmeasured = 0, features, label }) {
  const scope = features.length ? features.join(', ') : coverage.fallback;
  const measured = covered + uncovered;
  const total = measured + unmeasured;
  const pct = measured > 0 ? Math.round((covered / measured) * 100) : null;

  return (
    <div style={{ fontFamily: 'var(--font-ui)', fontSize: 'var(--text-xs)' }}>
      <div
        style={{
          display: 'flex',
          justifyContent: 'space-between',
          marginBottom: 'var(--space-1)',
          color: 'var(--text-primary)',
        }}
      >
        <span>{label}</span>
        <span style={{ fontFamily: 'var(--font-mono)' }}>
          {pct === null ? 'not measured' : `${pct}%`}
        </span>
      </div>
      <div
        role="img"
        aria-label={
          pct === null
            ? coverage.empty
            : `${covered} covered, ${uncovered} uncovered, ${unmeasured} unmeasured`
        }
        style={{
          display: 'flex',
          height: 'var(--space-2)',
          borderRadius: 'var(--radius-sm)',
          overflow: 'hidden',
          background: 'var(--run-unmeasured-fill)',
        }}
      >
        {total > 0 && covered > 0 && (
          <span style={{ width: `${(covered / total) * 100}%`, background: 'var(--run-passed-fill)' }} />
        )}
        {total > 0 && uncovered > 0 && (
          <span style={{ width: `${(uncovered / total) * 100}%`, background: 'var(--run-failed-fill)' }} />
        )}
      </div>
      <div
        style={{
          display: 'flex',
          gap: 'var(--space-3)',
          marginTop: 'var(--space-1)',
          color: 'var(--text-secondary)',
        }}
      >
        <span>{covered} covered</span>
        <span>{uncovered} uncovered</span>
        <span style={{ color: 'var(--run-unmeasured-fg)' }}>{unmeasured} unmeasured</span>
      </div>
      <div style={{ marginTop: 'var(--space-1)', color: 'var(--run-unmeasured-fg)' }}>
        {scope !== null && (
          <>
            {coverage.prefix}{' '}
            <span style={{ fontFamily: 'var(--font-mono)' }}>{scope}</span>.{' '}
          </>
        )}
        {coverage.note}
      </div>
    </div>
  );
}
