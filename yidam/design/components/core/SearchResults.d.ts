import { RefObject, ReactNode } from 'react';

export interface SearchResultsProps {
  state: 'idle' | 'loading' | 'empty' | 'error' | 'ready';
  message: string;
  onRetry?: () => void;
  onClear?: () => void;
  clearLabel?: string;
  /** Stable target for clear and retry, typically the search input. */
  returnFocusRef?: RefObject<HTMLElement | null>;
  children?: ReactNode;
}

export declare function SearchResults(props: SearchResultsProps): JSX.Element;
