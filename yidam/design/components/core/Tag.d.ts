import { ReactNode } from 'react';

/**
 * Removable label chip. Use for user-editable lists of concepts, ontology classes,
 * or linked node references. For read-only labels use Badge instead. `tone-1` and `tone-2` are
 * the parent's names for gold and rigpa.
 */
export interface TagProps {
  children: ReactNode;
  /** If provided, renders a remove (×) button */
  onRemove?: () => void;
  variant?: 'default' | 'gold' | 'rigpa' | 'ma' | 'tone-1' | 'tone-2';
  disabled?: boolean;
}

export declare function Tag(props: TagProps): JSX.Element;
