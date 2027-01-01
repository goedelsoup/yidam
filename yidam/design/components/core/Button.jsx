import React from 'react';

const SIZES = {
  sm: { padding: '5px 12px', fontSize: 'var(--text-xs)',  minHeight: 'var(--control-height-sm)' },
  md: { padding: '7px 16px', fontSize: 'var(--text-sm)',  minHeight: 'var(--control-height-md)' },
  lg: { padding: '10px 20px', fontSize: 'var(--text-base)', minHeight: 'var(--control-height-lg)' },
};

export function Button({
  variant = 'primary',
  size = 'md',
  disabled = false,
  type = 'button',
  href,
  children,
  onClick,
  style: styleProp,
  ...rest
}) {
  // With an address it is a link, for an action that goes to another page. A link cannot be disabled, so a
  // disabled one has no address, and says so to a screen reader.
  const link = href !== undefined;
  const Element = link ? 'a' : 'button';
  const own = !link ? { type, disabled } : disabled ? { role: 'link', 'aria-disabled': true } : { href };

  return (
    <Element
      {...own}
      onClick={link && disabled ? undefined : onClick}
      style={{
        display: 'inline-flex', alignItems: 'center', justifyContent: 'center',
        gap: 'var(--space-1-5)', fontFamily: 'var(--font-ui)', fontWeight: 'var(--weight-medium)',
        letterSpacing: '0.01em', borderRadius: 'var(--radius-md)',
        borderWidth: '1px', borderStyle: 'solid', cursor: disabled ? 'not-allowed' : 'pointer',
        opacity: disabled ? 0.45 : 1, transition: 'var(--transition-colors)',
        whiteSpace: 'nowrap', lineHeight: 1, userSelect: 'none',
        // A button has these two already.
        ...(link && { textDecoration: 'none', boxSizing: 'border-box' }),
        ...SIZES[size],
        ...styleProp,
      }}
      data-ds-button={variant}
      {...rest}
    >
      {children}
    </Element>
  );
}
