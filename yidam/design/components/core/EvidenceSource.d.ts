import { ReactNode } from 'react';

/** Source attribution with optional surrounding text. */
export interface EvidenceSourceProps {
  label?: ReactNode;
  children: ReactNode;
  passage?: ReactNode;
}

export declare function EvidenceSource(props: EvidenceSourceProps): JSX.Element;
