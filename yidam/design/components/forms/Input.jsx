import React, { useId, useState } from 'react';

export function Input({
  label, value, onChange, placeholder, error, helper,
  disabled = false, size = 'md', prefix, suffix,
  type = 'text', id, inputRef, style: styleProp,
  onFocus, onBlur, 'aria-describedby': describedBy, 'aria-invalid': invalid, ...rest
}) {
  const [focused, setFocused] = useState(false);
  const generatedId = useId();
  const inputId = id ?? generatedId;
  const hintId = error || helper ? `${generatedId}-hint` : undefined;

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 'var(--field-gap)', lineHeight: 'var(--field-leading)', ...styleProp }}>
      {label && (
        <label htmlFor={inputId} style={{
          fontFamily: 'var(--font-ui)', fontSize: 'var(--text-sm)', fontWeight: 'var(--weight-medium)',
          color: error ? 'var(--field-error-text)' : 'var(--text-primary)',
        }}>
          {label}
        </label>
      )}
      <div style={{ position: 'relative', display: 'flex', alignItems: 'center' }}>
        {prefix && (
          <span style={{
            position: 'absolute', left: '10px', color: 'var(--text-tertiary)',
            display: 'flex', alignItems: 'center', pointerEvents: 'none',
          }}>
            {prefix}
          </span>
        )}
        <input
          ref={inputRef} id={inputId} type={type} value={value} onChange={onChange}
          placeholder={placeholder} disabled={disabled}
          aria-describedby={[describedBy, hintId].filter(Boolean).join(' ') || undefined}
          aria-invalid={error ? true : invalid}
          onFocus={event => { setFocused(true); onFocus?.(event); }}
          onBlur={event => { setFocused(false); onBlur?.(event); }}
          style={{
            width: '100%', boxSizing: 'border-box',
            minHeight: size === 'sm' ? 'var(--field-height-sm)' : 'var(--field-height-md)', lineHeight: 'var(--control-leading)',
            fontFamily: 'var(--font-ui)',
            fontSize: size === 'sm' ? 'var(--text-xs)' : 'var(--text-sm)',
            color: 'var(--text-primary)',
            background: disabled ? 'var(--surface-overlay)' : 'var(--surface-raised)',
            border: `1px solid ${error ? 'var(--field-error-text)' : focused ? 'var(--border-focus)' : 'var(--control-border)'}`,
            borderRadius: 'var(--radius-md)',
            paddingBlock: size === 'sm' ? '5px' : 'var(--space-2)',
            paddingLeft: prefix ? 'var(--space-8)' : size === 'sm' ? 'var(--space-2-5)' : 'var(--space-3)',
            paddingRight: suffix ? 'var(--space-8)' : size === 'sm' ? 'var(--space-2-5)' : 'var(--space-3)',
            outline: focused ? '2px solid transparent' : 'none',
            boxShadow: focused ? 'var(--shadow-focus)' : 'var(--shadow-inset)',
            transition: 'border-color var(--duration-fast) var(--ease-standard), box-shadow var(--duration-fast) var(--ease-standard)',
            cursor: disabled ? 'not-allowed' : 'text',
            opacity: disabled ? 0.6 : 1,
          }}
          {...rest}
        />
        {suffix && (
          <span style={{
            position: 'absolute', right: '10px', color: 'var(--text-tertiary)',
            display: 'flex', alignItems: 'center', pointerEvents: 'none',
          }}>
            {suffix}
          </span>
        )}
      </div>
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
