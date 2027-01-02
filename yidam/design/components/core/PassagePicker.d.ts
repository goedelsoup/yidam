import { Ref } from 'react';

export interface Passage {
  /** Unique within this list, including for passages from the same node. */
  id: string;
  node: string;
  quote: string;
  source?: string;
  standing?: string | null;
}

export interface PassagePickerProps {
  label: string;
  passages: readonly Passage[];
  /** Literal text to highlight without altering the selected passage. */
  match?: string;
  selectedRef?: Ref<HTMLInputElement>;
  selectedId: string | null;
  onSelect: (passage: Passage) => void;
}

export declare function PassagePicker(props: PassagePickerProps): JSX.Element | null;
