import { ReactNode } from 'react';

/** Labelled facts and values in a description list. */
export interface FactListProps {
  items: ReadonlyArray<{ id?: string; label: ReactNode; value: ReactNode }>;
}

export declare function FactList(props: FactListProps): JSX.Element | null;
