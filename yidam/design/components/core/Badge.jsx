import React from 'react';

const VARIANTS = {
  default:   { background: 'var(--surface-overlay)', color: 'var(--text-secondary)', border: '1px solid var(--border-ui)'       },
  gold:      { background: 'var(--tone-gold-bg)',   color: 'var(--tone-gold-fg)',   border: '1px solid var(--tone-gold-border)'},
  rigpa:     { background: 'var(--tone-rigpa-bg)',  color: 'var(--tone-rigpa-fg)',  border: '1px solid var(--tone-rigpa-border)'},
  ma:        { background: 'var(--tone-ma-bg)',     color: 'var(--tone-ma-fg)',     border: '1px solid var(--tone-ma-border)'  },
  verified:  { background: 'var(--status-verified-bg)',  color: 'var(--status-verified-fg)',  border: '1px solid var(--status-verified-border)' },
  inference: { background: 'var(--status-inference-bg)', color: 'var(--status-inference-fg)', border: '1px solid var(--status-inference-border)' },
  open:      { background: 'var(--status-open-bg)',      color: 'var(--status-open-fg)',      border: '1px solid var(--status-open-border)' },
  'tone-1':  { background: 'var(--tone-1-bg)', color: 'var(--tone-1-fg)', border: '1px solid var(--tone-1-border)' },
  'tone-2':  { background: 'var(--tone-2-bg)', color: 'var(--tone-2-fg)', border: '1px solid var(--tone-2-border)' },
  inverse:   { background: 'var(--surface-inverse)', color: 'var(--text-inverse)', border: '1px solid transparent'           },
};

export function Badge({ variant = 'default', size = 'md', dot = false, children }) {
  const sizeStyle = size === 'sm'
    ? { padding: '1px 5px', fontSize: 'var(--text-2xs)' }
    : { padding: '2px 7px', fontSize: 'var(--text-xs)'  };

  return (
    <span style={{
      display: 'inline-flex', alignItems: 'center', gap: '4px',
      borderRadius: 'var(--radius-sm)', fontFamily: 'var(--font-ui)',
      fontWeight: 500, whiteSpace: 'nowrap', lineHeight: 1.4,
      ...sizeStyle,
      ...(VARIANTS[variant] || VARIANTS.default),
    }}>
      {dot && (
        <span style={{
          width: '5px', height: '5px', borderRadius: '50%',
          background: 'currentColor', flexShrink: 0,
        }} />
      )}
      {children}
    </span>
  );
}
