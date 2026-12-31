import { ReactNode } from 'react';

/**
 * Small semantic label. Variants map to the system's color vocabulary:
 * gold for earned/primary, rigpa for resolved states, ma for active inquiry,
 * and the three claim-state variants for epistemic annotation. `tone-1` and `tone-2` are the
 * parent's names for gold and rigpa.
 */
export interface BadgeProps {
  variant?: 'default' | 'gold' | 'rigpa' | 'ma' | 'verified' | 'inference' | 'open' | 'tone-1' | 'tone-2' | 'inverse';
  size?: 'sm' | 'md';
  /** Prepends a small colored dot */
  dot?: boolean;
  children: ReactNode;
}

export declare function Badge(props: BadgeProps): JSX.Element;
