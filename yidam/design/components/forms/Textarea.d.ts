import { CSSProperties, ChangeEventHandler, FocusEventHandler, AriaAttributes } from 'react';

/**
 * Multi-line text input for long-form writing. Uses --font-serif, because the field expects
 * prose.
 */
export interface TextareaProps {
  label?: string;
  value?: string;
  onChange?: ChangeEventHandler<HTMLTextAreaElement>;
  onFocus?: FocusEventHandler<HTMLTextAreaElement>;
  onBlur?: FocusEventHandler<HTMLTextAreaElement>;
  'aria-describedby'?: AriaAttributes['aria-describedby'];
  'aria-invalid'?: AriaAttributes['aria-invalid'];
  placeholder?: string;
  error?: string;
  helper?: string;
  disabled?: boolean;
  rows?: number;
  id?: string;
  style?: CSSProperties;
}

export declare function Textarea(props: TextareaProps): JSX.Element;
