import { CSSProperties } from 'react';

/**
 * Avatar for a person or an agent. People render as circles and agents as rounded
 * squares, which tells the two apart without ranking either.
 */
export interface AvatarProps {
  /** Name, used to generate initials */
  name?: string;
  /** Optional image URL */
  src?: string;
  size?: 'xs' | 'sm' | 'md' | 'lg';
  /** human → circle · agent → rounded square */
  variant?: 'human' | 'agent';
  style?: CSSProperties;
}

export declare function Avatar(props: AvatarProps): JSX.Element;
