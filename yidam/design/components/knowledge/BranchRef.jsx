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
    <span style={{ display: 'inline-flex', alignItems: 'center', gap: 'var(--space-1-5)', flexWrap: 'wrap', maxWidth: '100%', lineHeight: 'var(--leading-normal)' }}>
      <span style={{
        display: 'inline-flex', alignItems: 'center',
        padding: 'var(--reference-inset)', borderRadius: 'var(--radius-sm)',
        fontFamily: 'var(--font-mono)', fontSize: 'var(--reference-size)',
        fontWeight: 'var(--weight-regular)', minWidth: 0, overflowWrap: 'anywhere',
        ...styles,
      }}>
        {display}
      </span>
      {commit && (
        <span style={{
          fontFamily: 'var(--font-mono)', fontSize: 'var(--reference-size)',
          color: 'var(--text-tertiary)',
        }}>
          @{commit.slice(0, 7)}
        </span>
      )}
    </span>
  );
}
