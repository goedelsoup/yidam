export interface MatchTextProps {
  text: string;
  query?: string;
}

export declare function MatchText(props: MatchTextProps): JSX.Element;
export declare namespace MatchText {
  /** Case-insensitive literal pattern, or null for a blank query. */
  function pattern(query: string): RegExp | null;
}
