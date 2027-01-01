import { ReactNode } from 'react';

/** A writer’s response in their own words. */
export interface EvidenceAnswerProps {
  label: ReactNode;
  children: ReactNode;
}

export declare function EvidenceAnswer(props: EvidenceAnswerProps): JSX.Element;
