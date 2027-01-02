import { ReactNode } from 'react';

export interface SearchResultsProps {
  state: 'idle' | 'loading' | 'empty' | 'error' | 'ready';
  message: string;
  onRetry?: () => void;
  children?: ReactNode;
}

export declare function SearchResults(props: SearchResultsProps): JSX.Element;
