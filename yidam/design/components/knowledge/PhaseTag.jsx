import React from 'react';

const PHASE = {
  Investigation: { bg: 'var(--phase-investigation-bg)', fg: 'var(--phase-investigation-fg)', border: 'color-mix(in srgb, var(--phase-investigation-fg) 25%, transparent)' },
  Extraction:    { bg: 'var(--phase-extraction-bg)',    fg: 'var(--phase-extraction-fg)',    border: 'color-mix(in srgb, var(--phase-extraction-fg) 25%, transparent)' },
  Synthesis:     { bg: 'var(--phase-synthesis-bg)',     fg: 'var(--phase-synthesis-fg)',     border: 'color-mix(in srgb, var(--phase-synthesis-fg) 25%, transparent)' },
  Assessment:    { bg: 'var(--phase-assessment-bg)',    fg: 'var(--phase-assessment-fg)',    border: 'color-mix(in srgb, var(--phase-assessment-fg) 25%, transparent)' },
};

export function PhaseTag({ phase }) {
  const s = PHASE[phase] || PHASE.Investigation;
  return (
    <span style={{
      display: 'inline-flex', alignItems: 'center',
      padding: 'var(--reference-inset)', lineHeight: 'var(--leading-normal)',
      borderRadius: 'var(--radius-sm)',
      fontFamily: 'var(--font-ui)',
      fontSize: 'var(--reference-size)',
      fontWeight: 'var(--weight-medium)',
      letterSpacing: 'var(--tracking-wider)',
      textTransform: 'uppercase',
      whiteSpace: 'nowrap',
      background: s.bg, color: s.fg,
      border: `1px solid ${s.border}`,
    }}>
      {phase}
    </span>
  );
}
