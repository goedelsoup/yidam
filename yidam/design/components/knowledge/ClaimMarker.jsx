import React from 'react';

const MARKER_STYLES = {
  verified:  { bg: 'var(--status-verified-bg)',  fg: 'var(--status-verified-fg)',  border: 'var(--status-verified-border)'  },
  inference: { bg: 'var(--status-inference-bg)', fg: 'var(--status-inference-fg)', border: 'var(--status-inference-border)' },
  open:      { bg: 'var(--status-open-bg)',      fg: 'var(--status-open-fg)',      border: 'var(--status-open-border)'      },
};

/**
 * Inline epistemic annotation: [verified], [inference], or [open].
 * Renders in monospace to clearly distinguish from surrounding prose.
 */
export function ClaimMarker({ type = 'open', annotation }) {
  const s = MARKER_STYLES[type] || MARKER_STYLES.open;

  return (
    <span style={{
      display: 'inline-flex', alignItems: 'baseline', gap: 'var(--space-1-5)',
      maxWidth: '100%', boxSizing: 'border-box',
      padding: 'var(--reference-inset)',
      borderRadius: 'var(--radius-sm)',
      fontFamily: 'var(--font-mono)',
      fontSize: 'max(var(--reference-size), 0.78em)',         /* scales with surrounding text */
      fontWeight: 500,
      lineHeight: 'var(--leading-snug)',
      whiteSpace: 'nowrap',
      verticalAlign: 'baseline',
      background: s.bg,
      color: s.fg,
      border: `1px solid ${s.border}`,
    }}>
      [{type}]
      {annotation && (
        <span style={{
          fontFamily: 'var(--font-serif)',
          fontStyle: 'italic',
          fontWeight: 400,
          whiteSpace: 'normal', overflowWrap: 'anywhere', minWidth: 0,
        }}>
          {annotation}
        </span>
      )}
    </span>
  );
}
