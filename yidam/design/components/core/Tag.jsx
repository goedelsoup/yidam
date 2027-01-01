import React from 'react';
import { tagStyles } from './labelStyles.js';

export function Tag({ children, onRemove, variant = 'default', disabled = false }) {
  return (
    <span style={{
      display: 'inline-flex', alignItems: 'center', gap: 'var(--space-1)',
      padding: 'var(--label-inset)', borderRadius: 'var(--radius-full)',
      fontFamily: 'var(--font-ui)', fontSize: 'var(--text-xs)', fontWeight: 400,
      lineHeight: 'var(--leading-normal)', whiteSpace: 'nowrap',
      ...(tagStyles[variant] || tagStyles.default),
    }}>
      {children}
      {onRemove && !disabled && (
        <button type="button" data-ds-remove=""
          onClick={(e) => { e.stopPropagation(); onRemove(); }}
          style={{
            display: 'inline-flex', alignItems: 'center', justifyContent: 'center',
            width: '14px', height: '14px', padding: 0, margin: 0,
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
