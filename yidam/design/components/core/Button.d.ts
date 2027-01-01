import { ReactNode, CSSProperties, MouseEventHandler } from 'react';

/**
 * Primary action surface. Use `primary` for the single most important action,
 * `ghost` for secondary actions alongside a primary, `subtle` for tertiary
 * or icon-adjacent contexts. Reserve `danger` for destructive confirmation steps.
 *
 * @startingPoint section="Core" subtitle="Action button — primary / ghost / subtle" viewport="500x140"
 */
export interface ButtonProps {
  id?: string;
  'aria-label'?: string;
  'aria-pressed'?: boolean;
  'aria-describedby'?: string;
  /** Visual variant */
  variant?: 'primary' | 'ghost' | 'subtle' | 'danger';
  /** Size */
  size?: 'sm' | 'md' | 'lg';
  /** Disables click and applies reduced opacity. A disabled link has no address, and says `aria-disabled` */
  disabled?: boolean;
  /** HTML type attribute. Ignored with `href` */
  type?: 'button' | 'submit' | 'reset';
  /** An address. With one, this renders a link that looks the same, for an action that goes to another page */
  href?: string;
  children: ReactNode;
  onClick?: MouseEventHandler<HTMLButtonElement | HTMLAnchorElement>;
  style?: CSSProperties;
}

export declare function Button(props: ButtonProps): JSX.Element;
