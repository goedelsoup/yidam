// The contract of the yidam plugin's hooks module: the values it keeps in `$.state`, and
// the shape of a review as the pane, the slash command and the tool share it.
//
// Every field here is copied out of a `yidam ... --format json` report. The module
// arranges what the reports say; it derives no verdict of its own.

/**
 * What one `yidam` report run came to. A non-zero exit beside a readable
 * report is a verdict the CLI reached, so it is a `report` like any other.
 */
export type Outcome<T> =
  | { kind: 'report'; exitCode: number; data: T }
  /** The CLI declined to answer; `why` is its own sentence. */
  | { kind: 'refused'; why: string }
  /** No report could be read: a stale binary, a timeout, a missing command. */
  | { kind: 'unreadable'; why: string }

export type Commit = { short: string; kind: string; verb: string; subject: string }

export type CommitsData = {
  total: number
  epistemic: number
  operational: number
  entries: Commit[]
}

export type NodeChange = { node: string; status: string; label: string; claimsChanged: number }

export type EdgeChange = { status: string; from: string; relationship: string; to: string; claimsChanged: number }

export type DeltaData = { nodes: NodeChange[]; edges: EdgeChange[] }

/** One lint violation, beside the id and title of the check that raised it. */
export type Finding = { check: string; title: string; node: string; detail: string; severity: string }

export type LintData = {
  passed: boolean
  introduced: number
  baselined: number
  /** Violations outside the baseline, in the report's own order, less the off-vocabulary check's. */
  findings: Finding[]
  /** The `unrecognized-verb` check's violations: commits the vocabulary does not carry. */
  offVocabulary: Finding[]
}

export type GraphIssue = { node: string; issues: string[] }

export type GraphData = { passed: boolean; isEmpty: boolean; nodes: GraphIssue[]; classes: GraphIssue[] }

export type RegenBlock = { file: string; generator: string }

export type RegenData = { passed: boolean; stale: RegenBlock[]; unclaimed: RegenBlock[] }

export type AlignmentFinding = {
  concept: string
  name: string
  nearest: string | null
  file: string
  line: number | null
  question: string
}

export type AlignmentData = { introduced: number; aligned: number; findings: AlignmentFinding[] }

export type ScoreRow = { criterion: string; shown: string; evidence: string[] }

export type ScoreData = { source: string; rows: ScoreRow[]; questions: string[] }

/** What the working copy holds against where it left the mainline, for the header. */
export type FileStat = { base: string; files: number; added: number; removed: number }

export type Review = {
  root: string
  /** Whether `root` holds a `.yidam/` directory. */
  hasCorpus: boolean
  /** The range every ranged report was asked for; null when none could be found. */
  range: string | null
  /** How the range was arrived at, in words. */
  rangeNote: string
  branch: string | null
  /** The `yidam` block of the first report that answered. */
  binary: { version: string; commit: string } | null
  stat: FileStat | null
  commits: Outcome<CommitsData>
  delta: Outcome<DeltaData>
  graph: Outcome<GraphData>
  lint: Outcome<LintData>
  regen: Outcome<RegenData>
  alignment: Outcome<AlignmentData>
  score: Outcome<ScoreData>
}

export type ReviewState = {
  review: Review | null
  /** The range the last ask named, as typed; null when it named none. */
  asked: string | null
  isRunning: boolean
  /** Why the last ask produced no review, when it did not. */
  note: string | null
}

/** The loop band's one row, read off `yidam cycle --format json`. */
export type LoopLine = {
  /** The `owed` rows the report marks `due`. Being owed is not being broken. */
  due: number
  staleSteps: number
  inFlight: number
  blocking: number
  /** The first act `cycle` names, and why. */
  next: { act: string; why: string } | null
}

export type LoopState = { line: LoopLine | null; isHidden: boolean }

declare module 'claude-code' {
  interface PluginState {
    yidam: {
      review: Shaped<ReviewState>
      loop: Shaped<LoopState>
    }
  }
}
