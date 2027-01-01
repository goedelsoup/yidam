import React from 'react';
import { status } from './measurementText.js';

const SEGMENTS = [
  { key: 'asserted', fill: 'var(--run-passed-fill)',  label: status.success },
  { key: 'failed',   fill: 'var(--run-failed-fill)',  label: 'failed'   },
  { key: 'skipped',  fill: 'var(--run-skipped-fill)', label: 'skipped'  },
];

const HEIGHTS = { sm: 'var(--space-1)', md: 'var(--space-2)' };

export function StatusMeter({ asserted, failed = 0, skipped = 0, label, size = 'md' }) {
  const counts = { asserted, failed, skipped };
  const total = asserted + failed + skipped;
  const nothing = total === 0;
  const allSkipped = !nothing && asserted === 0 && failed === 0;

  return (
    <div style={{ fontFamily: 'var(--font-ui)', fontSize: 'var(--text-xs)' }}>
      {label && (
        <div style={{ color: 'var(--text-primary)', marginBottom: 'var(--space-1)' }}>{label}</div>
      )}
      <div
        role="img"
        aria-label={
          nothing
            ? status.empty.toLowerCase()
            : SEGMENTS.map((s) => `${counts[s.key]} ${s.label}`).join(', ')
        }
        style={{
          display: 'flex',
          height: HEIGHTS[size] || HEIGHTS.md,
          borderRadius: 'var(--radius-sm)',
          overflow: 'hidden',
          background: 'var(--run-unmeasured-fill)',
        }}
      >
        {!nothing && SEGMENTS.map((s) =>
          counts[s.key] > 0 ? (
            <span
              key={s.key}
              style={{ width: `${(counts[s.key] / total) * 100}%`, background: s.fill }}
            />
          ) : null,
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
        {SEGMENTS.map((s) => (
          <span key={s.key}>
            {counts[s.key]} {s.label}
          </span>
        ))}
      </div>
      {nothing && (
        <div style={{ color: 'var(--run-unmeasured-fg)', marginTop: 'var(--space-1)' }}>
          {status.empty}.
        </div>
      )}
      {allSkipped && (
        <div style={{ color: 'var(--run-skipped-fg)', marginTop: 'var(--space-1)' }}>
          {status.skipped}
        </div>
      )}
    </div>
  );
}
