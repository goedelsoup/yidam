import { ReactNode } from 'react';

/** A reported finding with an optional check identifier. */
export interface EvidenceFindingProps {
  label: ReactNode;
  check?: string;
  children: ReactNode;
}

export declare function EvidenceFinding(props: EvidenceFindingProps): JSX.Element;
