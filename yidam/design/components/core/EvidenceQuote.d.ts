import { ReactNode } from 'react';

/** A verbatim passage with preserved whitespace. */
export interface EvidenceQuoteProps {
  children: ReactNode;
  className?: string;
}

export declare function EvidenceQuote(props: EvidenceQuoteProps): JSX.Element;
