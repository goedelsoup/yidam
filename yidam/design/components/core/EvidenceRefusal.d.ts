import { ReactNode } from 'react';

/** A quoted refusal with optional attribution. */
export interface EvidenceRefusalProps {
  label: ReactNode;
  node?: ReactNode;
  children: ReactNode;
}

export declare function EvidenceRefusal(props: EvidenceRefusalProps): JSX.Element;
