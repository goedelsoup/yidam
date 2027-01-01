// These tones are available on both Badge and Tag.
export const extraTones = {
  gold:  { background: 'var(--tone-gold-bg)', color: 'var(--tone-gold-fg)', border: '1px solid var(--tone-gold-border)' },
  rigpa: { background: 'var(--tone-rigpa-bg)', color: 'var(--tone-rigpa-fg)', border: '1px solid var(--tone-rigpa-border)' },
  ma:    { background: 'var(--tone-ma-bg)', color: 'var(--tone-ma-fg)', border: '1px solid var(--tone-ma-border)' },
};

// Only a Badge can mark a claim state.
export const extraBadges = {
  verified:  { background: 'var(--status-verified-bg)', color: 'var(--status-verified-fg)', border: '1px solid var(--status-verified-border)' },
  inference: { background: 'var(--status-inference-bg)', color: 'var(--status-inference-fg)', border: '1px solid var(--status-inference-border)' },
  open:      { background: 'var(--status-open-bg)', color: 'var(--status-open-fg)', border: '1px solid var(--status-open-border)' },
};
