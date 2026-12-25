/**
 * What a page holds per buffer, and when it stops being about the text on screen — #2781.
 *
 * Pure, and apart from `NodeForm.jsx`, so `test/verdicts.mjs` can hold it: the failure it is
 * against is a green "Clean." over text nobody judged, and that is a matter of state, not markup.
 */

import type { Unjudged, Verdict } from './overlay.ts'

export interface Shown {
  /** The last verdict there was, or `null` where the buffer never had one. */
  diagnostics: Verdict['diagnostics'] | null
  /** Whether that verdict is about something other than the latest text. */
  stale: boolean
  /** Why the latest text has no verdict, where the server is up and could not judge it. */
  unjudged: string | null
}

export type Verdicts = Record<string, Shown>

export function judged(verdicts: Verdicts, { doc, diagnostics }: Verdict): Verdicts {
  return { ...verdicts, [doc]: { diagnostics, stale: false, unjudged: null } }
}

/** The earlier verdict is kept and marked, as it is when the child exits: it is still news. */
export function notJudged(verdicts: Verdicts, { doc, error }: Unjudged): Verdicts {
  const diagnostics = verdicts[doc]?.diagnostics ?? null
  return { ...verdicts, [doc]: { diagnostics, stale: true, unjudged: error } }
}

/** The child that judged all of these has gone. */
export function orphaned(verdicts: Verdicts): Verdicts {
  return Object.fromEntries(Object.entries(verdicts).map(([doc, v]) => [doc, { ...v, stale: true }]))
}
