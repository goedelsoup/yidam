import React, { useId, useState } from 'react';

export function Textarea({
  label, value, onChange, placeholder, error, helper,
  disabled = false, rows = 4, id, style: styleProp,
  onFocus, onBlur, 'aria-describedby': describedBy, 'aria-invalid': invalid, ...rest
}) {
  const [focused, setFocused] = useState(false);
  const generatedId = useId();
  const areaId = id ?? generatedId;
  const hintId = error || helper ? `${generatedId}-hint` : undefined;

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 'var(--field-gap)', lineHeight: 'var(--field-leading)', ...styleProp }}>
      {label && (
        <label htmlFor={areaId} style={{
          fontFamily: 'var(--font-ui)', fontSize: 'var(--text-sm)', fontWeight: 'var(--weight-medium)',
          color: error ? 'var(--field-error-text)' : 'var(--text-primary)',
        }}>
          {label}
        </label>
      )}
      <textarea
        id={areaId} value={value} onChange={onChange}
        placeholder={placeholder} disabled={disabled} rows={rows}
        aria-describedby={[describedBy, hintId].filter(Boolean).join(' ') || undefined}
        aria-invalid={error ? true : invalid}
        onFocus={event => { setFocused(true); onFocus?.(event); }}
        onBlur={event => { setFocused(false); onBlur?.(event); }}
        style={{
          width: '100%', boxSizing: 'border-box',
          fontFamily: 'var(--font-serif)',
          fontSize: 'var(--text-sm)',
          color: 'var(--text-primary)',
          background: disabled ? 'var(--surface-overlay)' : 'var(--surface-raised)',
          border: `1px solid ${error ? 'var(--field-error-text)' : focused ? 'var(--border-focus)' : 'var(--control-border)'}`,
          borderRadius: 'var(--radius-md)',
          padding: 'var(--space-inset-sm)',
          outline: focused ? '2px solid transparent' : 'none', resize: 'vertical',
          boxShadow: focused ? 'var(--shadow-focus)' : 'var(--shadow-inset)',
          lineHeight: 'var(--leading-relaxed)',
          transition: 'border-color var(--duration-fast) var(--ease-standard), box-shadow var(--duration-fast) var(--ease-standard)',
          cursor: disabled ? 'not-allowed' : 'text',
          opacity: disabled ? 0.6 : 1,
        }}
        {...rest}
      />
      {(error || helper) && (
        <span id={hintId} style={{
          fontFamily: 'var(--font-ui)', fontSize: 'var(--text-xs)',
          color: error ? 'var(--field-error-text)' : 'var(--text-tertiary)',
        }}>
          {error || helper}
        </span>
      )}
    </div>
  );
}
