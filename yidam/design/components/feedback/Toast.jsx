import React from 'react';

// Each variant is a ground and the ink that reads on it, both from roles that have a dark
// value. `--surface-inverse` / `--text-inverse` flip with the set, so `info` is a dark chip on
// a light page and a light chip on a dark one, as Tooltip is. The other three take a status
// or danger fill as the ground and `--text-inverse` as the ink, which is the inverse of that
// fill's partner text in each set. Not `--action-fg`: that is the text on the action BUTTON,
// and under the default sid theme the button is light gold, so `--action-fg` is near-black
// ink and would have put black text on these. The marker dot is drawn in the variant's own
// ink at reduced opacity, so it keeps the text's contrast against the ground in both sets.
const VARIANTS = {
  info:    { bg: 'var(--surface-inverse)',     fg: 'var(--text-inverse)' },
  success: { bg: 'var(--status-verified-fg)',  fg: 'var(--text-inverse)' },
  error:   { bg: 'var(--danger-bg)',           fg: 'var(--danger-fg)'    },
  warning: { bg: 'var(--status-inference-fg)', fg: 'var(--text-inverse)' },
};

export function Toast({ message, type = 'info', detail, onDismiss }) {
  const s = VARIANTS[type] || VARIANTS.info;

  return (
    <div style={{
      display: 'inline-flex', alignItems: 'flex-start', gap: 'var(--space-3)',
      padding: 'var(--space-3) var(--space-4)',
      background: s.bg, color: s.fg,
      borderRadius: 'var(--radius-xl)',
      boxShadow: 'var(--shadow-xl)',
      fontFamily: 'var(--font-ui)',
      maxWidth: '440px', minWidth: '240px',
      // A hairline in the toast's own ink, so it edges a dark chip and a light one alike.
      border: '1px solid color-mix(in srgb, currentColor 12%, transparent)',
    }}>
      <span style={{
        width: '6px', height: '6px', borderRadius: '50%', background: 'currentColor', opacity: 0.6,
        flexShrink: 0, marginTop: '5px',
      }} />
      <div style={{ flex: 1, minWidth: 0 }}>
        <div style={{ fontSize: 'var(--text-sm)', fontWeight: 500, lineHeight: 1.4 }}>{message}</div>
        {detail && (
          <div style={{ fontSize: 'var(--text-xs)', opacity: 0.75, marginTop: '2px', lineHeight: 1.4 }}>{detail}</div>
        )}
      </div>
      {onDismiss && (
        <button onClick={onDismiss} style={{
          background: 'none', border: 'none', cursor: 'pointer',
          color: 'inherit', opacity: 0.65, padding: '1px', flexShrink: 0,
          display: 'flex', alignItems: 'center', marginTop: '2px',
        }}>
          <svg width="12" height="12" viewBox="0 0 12 12" fill="none">
            <path d="M2 2l8 8M10 2L2 10" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round"/>
          </svg>
        </button>
      )}
    </div>
  );
}
