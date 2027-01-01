import React, { useEffect, useId, useRef, useState } from 'react';

const POSITION_STYLE = {
  top:    { bottom: 'calc(100% + 7px)', left: '50%', transform: 'translateX(-50%)' },
  bottom: { top:    'calc(100% + 7px)', left: '50%', transform: 'translateX(-50%)' },
  left:   { right:  'calc(100% + 7px)', top:  '50%', transform: 'translateY(-50%)' },
  right:  { left:   'calc(100% + 7px)', top:  '50%', transform: 'translateY(-50%)' },
};

export function Tooltip({ content, children, position = 'top', delay = 400 }) {
  const id = useId();
  const wrapper = useRef(null);
  const hint = useRef(null);
  const [active, setActive] = useState(false);
  const [dismissed, setDismissed] = useState(false);
  const trigger = content && React.isValidElement(children) && children.type !== React.Fragment
    ? React.cloneElement(children, {
        'aria-describedby': [children.props['aria-describedby'], id].filter(Boolean).join(' '),
      })
    : children;

  // A pointer can reveal the hint while keyboard focus is elsewhere. Dismiss
  // it before an enclosing dialog handles the same Escape.
  useEffect(() => {
    if (!content || !active || dismissed) return undefined;
    const doc = wrapper.current.ownerDocument;
    function escape(event) {
      // CSS owns the delay. A pending hint must not consume Escape.
      if (event.key !== 'Escape' || !hint.current || getComputedStyle(hint.current).visibility !== 'visible') return;
      event.stopPropagation();
      setDismissed(true);
    }
    doc.addEventListener('keydown', escape, true);
    return () => doc.removeEventListener('keydown', escape, true);
  }, [active, dismissed, content]);

  function enter() {
    setActive(true);
    setDismissed(false);
  }
  function leave() {
    if (!wrapper.current.matches(':hover, :focus-within')) setActive(false);
  }

  return (
    <span ref={wrapper} data-ds-tooltip={position} data-dismissed={dismissed || undefined}
      onFocus={enter} onBlur={leave} onMouseEnter={enter} onMouseLeave={leave}
      style={{ position: 'relative', display: 'inline-flex', transitionDelay: `${delay}ms` }}>
      {trigger}
      {content && (
        <span ref={hint} id={id} role="tooltip" style={{
          position: 'absolute', zIndex: 'var(--layer-tooltip)',
          // The inverse of the page, in both sets: a dark chip on light, a light chip on dark.
          background: 'var(--surface-inverse)',
          color: 'var(--text-inverse)',
          padding: '5px 9px',
          borderRadius: 'var(--radius-md)',
          fontFamily: 'var(--font-ui)',
          fontSize: 'var(--text-xs)',
          fontWeight: 400,
          whiteSpace: 'nowrap',
          boxShadow: 'var(--shadow-md)',
          lineHeight: 1.4,
          ...(POSITION_STYLE[position] || POSITION_STYLE.top),
        }}>
          {content}
        </span>
      )}
    </span>
  );
}
