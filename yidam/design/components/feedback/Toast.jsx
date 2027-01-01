import React from 'react';

// Each variant is a ground and the text colour that reads on it, both from roles that have a dark
// value. `--surface-inverse` / `--text-inverse` flip with the set, so `info` is a dark chip on
// a light page and a light chip on a dark one, as Tooltip is. `success` and
// `warning` take a notice role as the ground and `--text-inverse` as the text. Not `--action-fg`:
// that is the text on the action BUTTON, and a tool with a light button gives it a dark value,
// which would put dark text on these. The marker dot is drawn in the variant's own
// text colour at reduced opacity, so it keeps the text's contrast against the ground in both sets.
const VARIANTS = {
  info:    { bg: 'var(--surface-inverse)',     fg: 'var(--text-inverse)' },
  success: { bg: 'var(--notice-success-bg)',  fg: 'var(--text-inverse)' },
  error:   { bg: 'var(--notice-error-bg)',    fg: 'var(--notice-error-fg)' },
  warning: { bg: 'var(--notice-warning-bg)', fg: 'var(--text-inverse)' },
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
      // A hairline in the toast's own text colour, so it edges a dark chip and a light one alike.
      border: '1px solid color-mix(in srgb, currentColor 12%, transparent)',
    }}>
      <span style={{
        width: '6px', height: '6px', borderRadius: '50%', background: 'currentColor', opacity: 0.6,
        flexShrink: 0, marginTop: '5px',
      }} />
      <div role={type === 'error' ? 'alert' : 'status'} style={{ flex: 1, minWidth: 0, overflowWrap: 'anywhere' }}>
        <div style={{ fontSize: 'var(--text-sm)', fontWeight: 500, lineHeight: 1.4 }}>{message}</div>
        {detail && (
          <div style={{ fontSize: 'var(--text-xs)', marginTop: '2px', lineHeight: 1.4 }}>{detail}</div>
        )}
      </div>
      {onDismiss && (
        <button type="button" aria-label="Dismiss notification" onClick={onDismiss} style={{
          background: 'none', border: 'none', cursor: 'pointer',
          color: 'inherit', padding: 'var(--space-1-5)', flexShrink: 0,
          display: 'flex', alignItems: 'center', marginTop: 'calc(-1 * var(--space-0-5))',
        }}>
          <svg aria-hidden="true" width="12" height="12" viewBox="0 0 12 12" fill="none">
            <path d="M2 2l8 8M10 2L2 10" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round"/>
          </svg>
        </button>
      )}
    </div>
  );
}
