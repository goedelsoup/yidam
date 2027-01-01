import React, { useEffect, useId, useRef } from 'react';

// What a keyboard can land on. Hand-written rather than a dependency: the dialog
// only needs the first and last of these to wrap Tab around.
const FOCUSABLE = [
  'a[href]', 'area[href]', 'button:not([disabled])', 'input:not([disabled])',
  'select:not([disabled])', 'textarea:not([disabled])', 'iframe', 'audio[controls]',
  'video[controls]', '[contenteditable]:not([contenteditable="false"])',
  '[tabindex]:not([tabindex="-1"])',
].join(',');

// A modal dialog. While it is open it owns the keyboard: focus moves in, Tab and
// Shift+Tab wrap inside the panel, Escape closes it, and on close focus goes back to the
// element that had it before. `test/dialog.browser.mjs` exercises this in Chrome.
export function Dialog({ open = false, onClose, title, children, footer, initialFocusId, size = 'md' }) {
  const panel = useRef(null);
  const focusId = useRef(initialFocusId);
  const closeRef = useRef(onClose);
  const titleId = useId();
  const bodyId = useId();

  // Keep both props current without restarting the focus trap on each render.
  useEffect(() => { focusId.current = initialFocusId; }, [initialFocusId]);
  useEffect(() => { closeRef.current = onClose; }, [onClose]);

  useEffect(() => {
    if (!open) return undefined;
    const opener = document.activeElement;
    const node = panel.current;
    const focusable = () => Array.from(node?.querySelectorAll(FOCUSABLE) ?? []);
    // Resolve the requested control only on opening. Keep focus where the reader
    // moved it on subsequent renders, even if the preferred control changes.
    const items = focusable();
    const preferred = items.find(item => item.id === focusId.current);
    preferred?.focus();
    if (!node.contains(document.activeElement)) (items[0] ?? node).focus();

    function onKeyDown(e) {
      if (e.key === 'Escape') {
        e.stopPropagation();
        closeRef.current?.();
        return;
      }
      if (e.key !== 'Tab') return;
      const items = focusable();
      if (items.length === 0) {
        e.preventDefault();
        node?.focus();
        return;
      }
      const first = items[0];
      const last = items[items.length - 1];
      const inside = node?.contains(document.activeElement);
      if (e.shiftKey && (document.activeElement === first || !inside)) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && (document.activeElement === last || !inside)) {
        e.preventDefault();
        first.focus();
      }
    }

    document.addEventListener('keydown', onKeyDown);
    return () => {
      document.removeEventListener('keydown', onKeyDown);
      if (opener && typeof opener.focus === 'function') opener.focus();
    };
  }, [open]);

  if (!open) return null;

  const maxWidths = { sm: '400px', md: '560px', lg: '760px', xl: '960px' };

  return (
    <div
      onClick={e => { if (e.target === e.currentTarget) onClose?.(); }}
      style={{
        position: 'fixed', inset: 0, zIndex: 'var(--layer-dialog)',
        // The same on both grounds on purpose: a near-black at 48% dims a light page and a
        // dark one alike.
        background: 'var(--surface-scrim)',
        display: 'flex', alignItems: 'center', justifyContent: 'center',
        padding: 'var(--space-6)',
        backdropFilter: 'blur(2px)',
      }}
    >
      <div
        ref={panel}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        aria-describedby={bodyId}
        tabIndex={-1}
        style={{
          background: 'var(--surface-raised)',
          borderRadius: 'var(--radius-2xl)',
          boxShadow: 'var(--shadow-xl)',
          width: '100%',
          maxWidth: maxWidths[size] || maxWidths.md,
          border: '1px solid var(--border-ui)',
          maxHeight: '90vh',
          display: 'flex', flexDirection: 'column',
          outline: 'none',
        }}
      >
        {/* Header */}
        <div style={{
          display: 'flex', alignItems: 'center', justifyContent: 'space-between',
          padding: 'var(--panel-inset)',
          borderBottom: '1px solid var(--border-subtle)',
          flexShrink: 0,
        }}>
          <h2 id={titleId} style={{
            fontFamily: 'var(--font-display)', fontSize: 'var(--heading-size)',
            fontWeight: 'var(--heading-weight)', letterSpacing: 'var(--heading-tracking)', color: 'var(--text-primary)', margin: 0,
            lineHeight: 'var(--leading-snug)',
          }}>
            {title}
          </h2>
          {onClose && (
            <button type="button" aria-label="Close" onClick={onClose} style={{
              background: 'none', border: 'none', cursor: 'pointer', padding: '4px',
              color: 'var(--text-tertiary)', borderRadius: 'var(--radius-sm)',
              display: 'flex', alignItems: 'center', justifyContent: 'center',
              marginLeft: 'var(--space-3)',
            }}>
              <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                <path d="M3 3l10 10M13 3L3 13" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round"/>
              </svg>
            </button>
          )}
        </div>

        {/* Body */}
        <div id={bodyId} style={{ padding: 'var(--panel-inset)', overflowY: 'auto', flex: 1 }}>
          {children}
        </div>

        {/* Footer */}
        {footer && (
          <div style={{
            padding: 'var(--panel-footer-inset)', flexWrap: 'var(--panel-actions-wrap)',
            borderTop: '1px solid var(--border-subtle)',
            display: 'flex', justifyContent: 'flex-end', gap: 'var(--space-3)',
            flexShrink: 0,
          }}>
            {footer}
          </div>
        )}
      </div>
    </div>
  );
}
