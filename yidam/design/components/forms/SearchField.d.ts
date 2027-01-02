import { RefObject } from 'react';

export interface SearchFieldProps {
  label: string;
  hideLabel?: boolean;
  id?: string;
  inputRef?: RefObject<HTMLInputElement | null>;
  /** Accessible name for an optional clear button. */
  clearLabel?: string;
  value: string;
  onChange: (value: string) => void;
  /** Include a submit button and call only on explicit submission. */
  onSearch?: (query: string) => void;
  busy?: boolean;
  placeholder?: string;
  submitLabel?: string;
  size?: 'sm' | 'md';
}

export declare function SearchField(props: SearchFieldProps): JSX.Element;
