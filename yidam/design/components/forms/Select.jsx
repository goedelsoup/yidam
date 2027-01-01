import React, { useId, useState } from 'react';

export function Select({
  label, value, onChange, options = [], error, helper,
  disabled = false, size = 'md', placeholder, id, style: styleProp,
  onFocus, onBlur, 'aria-describedby': describedBy, 'aria-invalid': invalid, ...rest
}) {
  const [focused, setFocused] = useState(false);
  const generatedId = useId();
  const selectId = id ?? generatedId;
  const hintId = error || helper ? `${generatedId}-hint` : undefined;

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 'var(--field-gap)', lineHeight: 'var(--field-leading)', ...styleProp }}>
      {label && (
        <label htmlFor={selectId} style={{
          fontFamily: 'var(--font-ui)', fontSize: 'var(--text-sm)', fontWeight: 'var(--weight-medium)',
          color: error ? 'var(--field-error-text)' : 'var(--text-primary)',
        }}>
          {label}
        </label>
      )}
      <div style={{ position: 'relative' }}>
        <select
          id={selectId} value={value} onChange={onChange}
          disabled={disabled}
          aria-describedby={[describedBy, hintId].filter(Boolean).join(' ') || undefined}
          aria-invalid={error ? true : invalid}
          onFocus={event => { setFocused(true); onFocus?.(event); }}
          onBlur={event => { setFocused(false); onBlur?.(event); }}
          style={{
            width: '100%', appearance: 'none', boxSizing: 'border-box',
            minHeight: size === 'sm' ? 'var(--field-height-sm)' : 'var(--field-height-md)', lineHeight: 'var(--control-leading)',
            fontFamily: 'var(--font-ui)', fontSize: size === 'sm' ? 'var(--text-xs)' : 'var(--text-sm)',
            color: value ? 'var(--text-primary)' : 'var(--text-tertiary)',
            background: disabled ? 'var(--surface-overlay)' : 'var(--surface-raised)',
            border: `1px solid ${error ? 'var(--field-error-text)' : focused ? 'var(--border-focus)' : 'var(--control-border)'}`,
            borderRadius: 'var(--radius-md)',
            paddingBlock: size === 'sm' ? 'var(--space-1-5)' : 'var(--space-2)',
            paddingLeft: size === 'sm' ? 'var(--space-2-5)' : 'var(--space-3)',
            paddingRight: 'var(--space-8)',
            outline: focused ? '2px solid transparent' : 'none', cursor: disabled ? 'not-allowed' : 'pointer',
            boxShadow: focused ? 'var(--shadow-focus)' : 'var(--shadow-inset)',
            transition: 'border-color var(--duration-fast) var(--ease-standard), box-shadow var(--duration-fast) var(--ease-standard)',
            opacity: disabled ? 0.6 : 1,
          }}
          {...rest}
        >
          {placeholder && <option value="" disabled hidden>{placeholder}</option>}
          {options.map(opt => {
            const val = typeof opt === 'object' ? opt.value : opt;
            const lbl = typeof opt === 'object' ? opt.label : opt;
            return <option key={val} value={val}>{lbl}</option>;
          })}
        </select>
        <span style={{
          display: 'flex', position: 'absolute', right: 'var(--space-3)', top: '50%', transform: 'translateY(-50%)',
          pointerEvents: 'none', color: 'var(--text-tertiary)',
        }}>
          <svg width="12" height="12" viewBox="0 0 12 12" fill="none">
            <path d="M2 4l4 4 4-4" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round"/>
          </svg>
        </span>
      </div>
      {(error || helper) && (
        <span id={hintId} style={{ fontFamily: 'var(--font-ui)', fontSize: 'var(--text-xs)', color: error ? 'var(--field-error-text)' : 'var(--text-tertiary)' }}>
          {error || helper}
        </span>
      )}
    </div>
  );
}
