import { ReactNode } from 'react';

/** Wrap one focusable element that forwards aria-describedby. */
export interface TooltipProps {
  content: ReactNode;
  children: ReactNode;
  position?: 'top' | 'bottom' | 'left' | 'right';
  /** Delay in ms before appearing (default 400) */
  delay?: number;
}

export declare function Tooltip(props: TooltipProps): JSX.Element;
