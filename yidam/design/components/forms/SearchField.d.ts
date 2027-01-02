export interface SearchFieldProps {
  label: string;
  hideLabel?: boolean;
  id?: string;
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
