import React from 'react';

export function BranchRef({ branch, short = false, commit }) {
  const isMa    = branch?.startsWith('ma/');
  const isRigpa = branch?.startsWith('rigpa/');

  const styles = isMa ? {
    background: 'var(--tone-ma-bg)',    color: 'var(--tone-ma-fg)',    border: '1px solid var(--tone-ma-border)',
  } : isRigpa ? {
    background: 'var(--tone-rigpa-bg)', color: 'var(--tone-rigpa-fg)', border: '1px solid var(--tone-rigpa-border)',
  } : {
    background: 'var(--surface-overlay)', color: 'var(--text-secondary)', border: '1px solid var(--border-ui)',
  };

  const prefix = isMa ? 'ma/' : isRigpa ? 'rigpa/' : '';
  const stem   = branch?.slice(prefix.length) ?? branch;
  const display = short ? stem : branch;

  return (
    <span style={{ display: 'inline-flex', alignItems: 'center', gap: '5px', flexShrink: 0 }}>
      <span style={{
        display: 'inline-flex', alignItems: 'center',
        padding: '1px 7px', borderRadius: 'var(--radius-sm)',
        fontFamily: 'var(--font-mono)', fontSize: 'var(--text-xs)',
        fontWeight: 400, whiteSpace: 'nowrap', lineHeight: 1.6,
        ...styles,
      }}>
        {display}
      </span>
      {commit && (
        <span style={{
          fontFamily: 'var(--font-mono)', fontSize: 'var(--text-xs)',
          color: 'var(--text-tertiary)',
        }}>
          @{commit.slice(0, 7)}
        </span>
      )}
    </span>
  );
}
