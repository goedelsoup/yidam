import React, { useState } from 'react';

export function Tag({ children, onRemove, variant = 'default', disabled = false }) {
  const [hovered, setHovered] = useState(false);

  const variantStyles = {
    default: { background: 'var(--surface-overlay)', color: 'var(--text-primary)', border: '1px solid var(--border-ui)' },
    'tone-1': { background: 'var(--tone-1-bg)', color: 'var(--tone-1-fg)', border: '1px solid var(--tone-1-border)' },
    'tone-2': { background: 'var(--tone-2-bg)', color: 'var(--tone-2-fg)', border: '1px solid var(--tone-2-border)' },
    gold:    { background: 'var(--tone-gold-bg)',   color: 'var(--tone-gold-fg)',   border: '1px solid var(--tone-gold-border)' },
    rigpa:   { background: 'var(--tone-rigpa-bg)',  color: 'var(--tone-rigpa-fg)',  border: '1px solid var(--tone-rigpa-border)' },
    ma:      { background: 'var(--tone-ma-bg)',     color: 'var(--tone-ma-fg)',     border: '1px solid var(--tone-ma-border)' },
  };

  return (
    <span style={{
      display: 'inline-flex', alignItems: 'center', gap: '5px',
      padding: '3px 8px', borderRadius: 'var(--radius-full)',
      fontFamily: 'var(--font-ui)', fontSize: 'var(--text-xs)', fontWeight: 400,
      lineHeight: 1.4, whiteSpace: 'nowrap',
      ...(variantStyles[variant] || variantStyles.default),
    }}>
      {children}
      {onRemove && !disabled && (
        <button
          onClick={(e) => { e.stopPropagation(); onRemove(); }}
          onMouseEnter={() => setHovered(true)}
          onMouseLeave={() => setHovered(false)}
          style={{
            display: 'inline-flex', alignItems: 'center', justifyContent: 'center',
            width: '14px', height: '14px', padding: 0, margin: 0,
            background: hovered ? 'var(--border-ui)' : 'transparent',
            border: 'none', borderRadius: '50%', cursor: 'pointer',
            color: 'currentColor', transition: 'background var(--duration-fast)',
            flexShrink: 0,
          }}
          aria-label="Remove"
        >
          <svg width="8" height="8" viewBox="0 0 8 8" fill="none">
            <path d="M1 1l6 6M7 1L1 7" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round"/>
          </svg>
        </button>
      )}
    </span>
  );
}
