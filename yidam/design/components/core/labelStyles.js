import { extraTones, extraBadges } from './extraLabelStyles.js';

const tones = {
  ...extraTones,
  'tone-1': { background: 'var(--tone-1-bg)', color: 'var(--tone-1-fg)', border: '1px solid var(--tone-1-border)' },
  'tone-2': { background: 'var(--tone-2-bg)', color: 'var(--tone-2-fg)', border: '1px solid var(--tone-2-border)' },
};

export const badgeStyles = {
  ...extraBadges,
  ...tones,
  default: { background: 'var(--surface-overlay)', color: 'var(--text-secondary)', border: '1px solid var(--border-ui)' },
  inverse: { background: 'var(--surface-inverse)', color: 'var(--text-inverse)', border: '1px solid transparent' },
};

export const tagStyles = {
  ...tones,
  default: { background: 'var(--surface-overlay)', color: 'var(--text-primary)', border: '1px solid var(--border-ui)' },
};
