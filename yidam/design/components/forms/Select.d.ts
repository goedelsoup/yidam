import { CSSProperties, ChangeEventHandler, FocusEventHandler, AriaAttributes } from 'react';

/**
 * Styled native select dropdown. Options can be strings or { value, label } objects.
 * Native select is used intentionally — consistent accessibility without JS complexity.
 */
export interface SelectOption {
  value: string;
  label: string;
}

export interface SelectProps {
  size?: 'sm' | 'md';
  label?: string;
  value?: string;
  onChange?: ChangeEventHandler<HTMLSelectElement>;
  onFocus?: FocusEventHandler<HTMLSelectElement>;
  onBlur?: FocusEventHandler<HTMLSelectElement>;
  'aria-label'?: string;
  'aria-describedby'?: AriaAttributes['aria-describedby'];
  'aria-invalid'?: AriaAttributes['aria-invalid'];
  options?: (string | SelectOption)[];
  error?: string;
  helper?: string;
  disabled?: boolean;
  placeholder?: string;
  id?: string;
  style?: CSSProperties;
}

export declare function Select(props: SelectProps): JSX.Element;
