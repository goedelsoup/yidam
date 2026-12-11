// The review: seven reports read side by side, each kept as its own section,
// so one refusal never takes the others with it.
//
// Everything below arranges what a report said. A section's `passed` is the
// report's own field, copied; nothing here derives one.

import type {
  AlignmentData,
  CommitsData,
  DeltaData,
  FileStat,
  Finding,
  GraphData,
  GraphIssue,
  LintData,
  LoopLine,
  Outcome,
  RegenBlock,
  RegenData,
  Review,
  ScoreData,
} from '../types'
import { mergeBase, resolveTarget, runReport } from './yidam'
import type { CommandId, Engine, Report } from './yidam'

/** The most rows of one list a review keeps; the counts beside it stay whole. */
const KEEP = 200

type Rec = Record<string, unknown>

function rec(value: unknown): Rec {
  return typeof value === 'object' && value !== null && !Array.isArray(value) ? (value as Rec) : {}
}

function str(value: unknown): string {
  return typeof value === 'string' ? value : ''
}

function num(value: unknown): number {
  return typeof value === 'number' && Number.isFinite(value) ? value : 0
}

function list(value: unknown): Rec[] {
  return Array.isArray(value) ? value.map(rec) : []
}

function strings(value: unknown): string[] {
  return Array.isArray(value) ? value.filter((one): one is string => typeof one === 'string') : []
}

function mapped<T>(outcome: Outcome<Report>, read: (report: Report) => T): Outcome<T> {
  return outcome.kind === 'report' ? { kind: 'report', exitCode: outcome.exitCode, data: read(outcome.data) } : outcome
}

// ---------------------------------------------------------------- the range

export type RangeFound = {
  range: string | null
  note: string
  branch: string | null
  vcs: string | null
}

/**
 * The range to read: the one asked for, as asked, or else the work since HEAD
 * left the mainline. `yidam diff A..B` compares the two endpoints, so the
 * default names the merge base itself and not the mainline's tip.
 */
export async function resolveRange($: Engine, root: string, asked: string | null): Promise<RangeFound> {
  let copy = null
  try {
    copy = await $.vcs.detect({ path: root })
  } catch {
    // No working copy to read; an asked range still stands.
  }
  const branch = copy?.branch ?? null
  const vcs = copy?.vcs ?? null

  if (asked !== null) {
    if (asked.startsWith('-')) {
      return { range: null, note: `\`${asked}\` reads as a flag, not a range; name one such as main..HEAD`, branch, vcs }
    }
    return { range: asked, note: 'the range asked for', branch, vcs }
  }

  const mainline = copy?.defaultBranch ?? null
  const refs = mainline !== null && mainline !== '' ? [`origin/${mainline}`, mainline] : ['origin/main', 'main']
  const base = await mergeBase($, root, refs)
  if (base === null) {
    return { range: null, note: `no mainline to read against (tried ${refs.join(', ')}); name a range, such as main..HEAD`, branch, vcs }
  }
  return { range: `${base.sha}..HEAD`, note: `since this branch left ${base.ref}`, branch, vcs }
}

async function readStat($: Engine, root: string, vcs: string | null): Promise<FileStat | null> {
  if (vcs === null) return null
  try {
    const diff = await $.vcs.diff({ path: root, vcs, base: 'default', isStatOnly: true })
    if (diff.files === undefined) return null
    let added = 0
    let removed = 0
    for (const file of diff.files) {
      added += file.added
      removed += file.removed
    }
    return { base: diff.base, files: diff.files.length, added, removed }
  } catch {
    return null
  }
}

// ------------------------------------------------------- one reader a report

function readCommits(report: Report): CommitsData {
  return {
    total: num(report['total']),
    epistemic: num(report['epistemic']),
    operational: num(report['operational']),
    entries: list(report['entries'])
      .slice(0, KEEP)
      .map(one => ({ short: str(one['short']), kind: str(one['kind']), verb: str(one['verb']), subject: str(one['subject']) })),
  }
}

function readDelta(report: Report): DeltaData {
  return {
    nodes: list(report['nodes'])
      .slice(0, KEEP)
      .map(one => ({ node: str(one['node']), status: str(one['status']), label: str(one['label']), claimsChanged: num(one['claims_changed']) })),
    edges: list(report['edges'])
      .slice(0, KEEP)
      .map(one => ({ status: str(one['status']), from: str(one['from']), relationship: str(one['relationship']), to: str(one['to']), claimsChanged: num(one['claims_changed']) })),
  }
}

function readIssues(value: unknown): GraphIssue[] {
  return list(value)
    .slice(0, KEEP)
    .map(one => ({ node: str(one['node']), issues: strings(one['issues']) }))
}

function readGraph(report: Report): GraphData {
  return {
    passed: report['passed'] === true,
    isEmpty: report['corpus_empty'] === true,
    nodes: readIssues(report['nodes_with_issues']),
    classes: readIssues(report['classes_with_issues']),
  }
}

/** The check whose violations are commits the closed vocabulary does not carry. */
const OFF_VOCABULARY_CHECK = 'unrecognized-verb'

function readLint(report: Report): LintData {
  const gate = rec(report['gate'])
  const findings: Finding[] = []
  const offVocabulary: Finding[] = []
  for (const check of list(report['checks'])) {
    const id = str(check['id'])
    const title = str(check['title'])
    for (const violation of list(check['violations'])) {
      const finding: Finding = {
        check: id,
        title,
        node: str(violation['node']),
        detail: str(violation['detail']),
        // The violation's own severity: a check's default can be escalated per violation.
        severity: str(violation['severity']),
      }
      if (id === OFF_VOCABULARY_CHECK) offVocabulary.push(finding)
      else if (violation['in_baseline'] !== true) findings.push(finding)
    }
  }
  return {
    passed: gate['passed'] === true,
    introduced: num(gate['new_violations']),
    baselined: num(gate['baselined_violations']),
    findings: findings.slice(0, KEEP),
    offVocabulary: offVocabulary.slice(0, KEEP),
  }
}

function readBlocks(value: unknown): RegenBlock[] {
  return list(value)
    .slice(0, KEEP)
    .map(one => ({ file: str(one['file']), generator: str(one['generator']) }))
}

function readRegen(report: Report): RegenData {
  return { passed: report['passed'] === true, stale: readBlocks(report['stale']), unclaimed: readBlocks(report['unclaimed']) }
}

function readAlignment(report: Report): AlignmentData {
  return {
    introduced: num(report['introduced']),
    aligned: num(report['aligned']),
    findings: list(report['findings'])
      .slice(0, KEEP)
      .map(one => {
        const line = rec(one['span'])['line']
        return {
          concept: str(one['concept']),
          name: str(one['name']),
          nearest: typeof one['nearest'] === 'string' ? one['nearest'] : null,
          file: str(one['file']),
          line: typeof line === 'number' ? line : null,
          question: str(one['question']),
        }
      }),
  }
}

function readScore(report: Report): ScoreData {
  const score = rec(report['score'])
  return {
    source: str(score['source']),
    rows: list(score['rows']).map(one => {
      const reading = rec(one['reading'])
      const shown = str(reading['shown'])
      const why = str(reading['why'])
      return {
        criterion: str(one['criterion']),
        shown: shown !== '' ? shown : why !== '' ? `unmeasurable: ${why}` : str(reading['kind']),
        evidence: strings(one['evidence']).slice(0, KEEP),
      }
    }),
    questions: strings(score['questions']).slice(0, KEEP),
  }
}

/** The loop band's row, off `yidam cycle --format json`. */
export function loopLine(report: Report): LoopLine {
  const first = list(report['next'])[0]
  const act = first === undefined ? '' : str(first['act'])
  return {
    due: list(report['owed']).filter(one => one['state'] === 'due').length,
    staleSteps: list(report['stale_steps']).length,
    inFlight: list(report['in_flight']).length,
    blocking: list(report['blocking']).length,
    next: first === undefined || act === '' ? null : { act, why: str(first['why']) },
  }
}

/** Reads the loop for `root`; null when it holds no corpus or `cycle` gave no report. */
export async function collectLoop($: Engine, root: string): Promise<LoopLine | null> {
  const at = await resolveTarget($, root)
  if (!at.hasCorpus) return null
  const cycle = await runReport($, at, 'cycle', null)
  return cycle.kind === 'report' ? loopLine(cycle.data) : null
}

// --------------------------------------------------------------- the review

/** Reads one review of `root`: every report in parallel, each its own section. */
export async function collectReview($: Engine, ask: { root: string; range: string | null }): Promise<Review> {
  const [at, found] = await Promise.all([resolveTarget($, ask.root), resolveRange($, ask.root, ask.range)])
  const run = (id: CommandId) => runReport($, at, id, found.range)
  const [log, diff, graph, lint, regen, alignment, score, stat] = await Promise.all([
    run('log'),
    run('diff'),
    run('graph'),
    run('lint'),
    run('regen'),
    run('alignment'),
    run('score'),
    readStat($, ask.root, found.vcs),
  ])

  let binary: Review['binary'] = null
  for (const one of [log, diff, graph, lint, regen, alignment, score]) {
    if (one.kind !== 'report') continue
    const said = rec(one.data['yidam'])
    if (str(said['version']) === '') continue
    binary = { version: str(said['version']), commit: str(said['commit']) }
    break
  }

  return {
    root: ask.root,
    hasCorpus: at.hasCorpus,
    range: found.range,
    rangeNote: found.note,
    branch: found.branch,
    binary,
    stat,
    commits: mapped(log, readCommits),
    delta: mapped(diff, readDelta),
    graph: mapped(graph, readGraph),
    lint: mapped(lint, readLint),
    regen: mapped(regen, readRegen),
    alignment: mapped(alignment, readAlignment),
    score: mapped(score, readScore),
  }
}

// ------------------------------------------------------------- arrangement

export type Tone = 'head' | 'plain' | 'dim' | 'good' | 'bad' | 'warn'

/** One line of the review as the pane draws it. */
export type Row = { text: string; tone: Tone }

/** A range as shown: a full commit id cut to the eight characters `yidam log` prints. */
export function shortRange(range: string): string {
  return range.replace(/\b([0-9a-f]{8})[0-9a-f]{32,56}\b/g, '$1')
}

function count(n: number, one: string, many: string = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`
}

function unread(outcome: { kind: 'refused' | 'unreadable'; why: string }): Row {
  return outcome.kind === 'refused'
    ? { text: `  yidam declined: ${outcome.why}`, tone: 'dim' }
    : { text: `  not read: ${outcome.why}`, tone: 'warn' }
}

function verdict(passed: boolean): { word: string; tone: Tone } {
  return passed ? { word: 'passed', tone: 'good' } : { word: 'failed', tone: 'bad' }
}

/** What `regen --check` found, as a count: the words for it where its verdict gates nothing. */
function regenFound(data: { stale: unknown[] }): string {
  return count(data.stale.length, 'stale block')
}

function severityTone(severity: string): Tone {
  return severity === 'error' ? 'bad' : severity === 'warn' ? 'warn' : 'dim'
}

/** The review as rows, top to bottom: header, commits, knowledge, gates, advisory. */
export function reviewRows(review: Review): Row[] {
  const rows: Row[] = []
  const push = (text: string, tone: Tone = 'plain') => rows.push({ text, tone })

  const where = [review.branch, review.range === null ? null : shortRange(review.range)].filter(one => one !== null && one !== '')
  push(where.length === 0 ? 'no range' : where.join(' · '), 'head')
  const facts = [review.rangeNote]
  if (review.stat !== null) {
    facts.push(`working copy vs ${review.stat.base}: ${count(review.stat.files, 'file')} +${review.stat.added} -${review.stat.removed}`)
  }
  if (review.binary !== null) facts.push(`yidam ${review.binary.version}`)
  push(facts.join(' · '), 'dim')
  if (!review.hasCorpus) push('no .yidam/ here: only the reports that read plain git history answer', 'dim')

  // Commits
  const commits = review.commits
  if (commits.kind === 'report') {
    const said = commits.data
    push(`Commits · ${said.total} (${said.epistemic} epistemic, ${said.operational} operational)`, 'head')
    const lint = review.lint.kind === 'report' ? review.lint.data : null
    for (const entry of said.entries) {
      const flagged = lint?.offVocabulary.find(one => one.node !== '' && (entry.short.startsWith(one.node) || one.node.startsWith(entry.short)))
      if (flagged !== undefined) {
        push(`  ${entry.short} ${entry.subject}`, 'warn')
        push(`      off-vocabulary: ${flagged.detail}`, 'warn')
      } else {
        push(`  ${entry.short} ${entry.subject}`, entry.kind === 'operational' ? 'dim' : 'plain')
      }
    }
    if (said.total > said.entries.length) push(`  +${said.total - said.entries.length} more`, 'dim')
  } else {
    push('Commits', 'head')
    rows.push(unread(commits))
  }

  // Knowledge
  const delta = review.delta
  if (delta.kind === 'report') {
    const said = delta.data
    push(`Knowledge · ${count(said.nodes.length, 'node')}, ${count(said.edges.length, 'edge')}`, 'head')
    if (said.nodes.length === 0 && said.edges.length === 0) push('  this range changes nothing the graph holds', 'dim')
    for (const node of said.nodes) {
      const claims = node.claimsChanged > 0 ? ` (${count(node.claimsChanged, 'claim')} changed)` : ''
      push(`  ${node.status} ${node.node}${node.label !== '' ? ` "${node.label}"` : ''}${claims}`)
    }
    for (const edge of said.edges) {
      const claims = edge.claimsChanged > 0 ? ` (${count(edge.claimsChanged, 'claim')} changed)` : ''
      push(`  ${edge.status} ${edge.from} -${edge.relationship}-> ${edge.to}${claims}`)
    }
  } else {
    push('Knowledge', 'head')
    rows.push(unread(delta))
  }

  // Gates: the three a corpus's CI runs. Where there is no corpus there is no
  // such CI to speak for, so a verdict that still answers is not headed as its.
  push(review.hasCorpus ? 'Gates · what CI will say' : "Gates · a corpus's CI runs these; this folder is not one", 'head')
  const graph = review.graph
  if (graph.kind === 'report') {
    const said = verdict(graph.data.passed)
    push(`  graph-check ${said.word}${graph.data.isEmpty ? ' (the corpus is empty)' : ''}`, said.tone)
    for (const one of [...graph.data.nodes, ...graph.data.classes]) {
      for (const issue of one.issues) push(`      ${one.node}: ${issue}`)
    }
  } else {
    push('  graph-check', 'plain')
    rows.push(unread(graph))
  }
  const lint = review.lint
  if (lint.kind === 'report') {
    const said = verdict(lint.data.passed)
    push(`  lint ${said.word} · ${lint.data.introduced} introduced, ${lint.data.baselined} baselined`, said.tone)
    for (const one of lint.data.findings) push(`      ${one.severity} ${one.check} ${one.node}: ${one.detail}`, severityTone(one.severity))
  } else {
    push('  lint', 'plain')
    rows.push(unread(lint))
  }
  const regen = review.regen
  if (regen.kind === 'report' && !review.hasCorpus) {
    // `regen --check` answers wherever a REGEN block is, and no CI here gates on
    // what it says: what it found is drawn, without a verdict's word or colour.
    push(`  regen --check · ${regenFound(regen.data)}, ${regen.data.unclaimed.length} unclaimed · nothing here gates on it`)
    for (const one of regen.data.stale) push(`      stale ${one.file} (${one.generator})`)
    for (const one of regen.data.unclaimed) push(`      unclaimed ${one.file} (${one.generator})`)
  } else if (regen.kind === 'report') {
    const said = verdict(regen.data.passed)
    push(`  regen --check ${said.word}`, said.tone)
    for (const one of regen.data.stale) push(`      stale ${one.file} (${one.generator})`)
    for (const one of regen.data.unclaimed) push(`      unclaimed ${one.file} (${one.generator})`)
  } else {
    push('  regen --check', 'plain')
    rows.push(unread(regen))
  }

  // Advisory: reports that never gate.
  push('Advisory · questions, never a gate', 'head')
  const alignment = review.alignment
  if (alignment.kind === 'report') {
    const whose = review.range === null ? " (yidam's own default range)" : ''
    push(`  alignment${whose} · ${alignment.data.introduced} introduced, ${alignment.data.aligned} aligned`)
    for (const one of alignment.data.findings) {
      const at = one.line === null ? one.file : `${one.file}:${one.line}`
      push(`      ${one.concept} "${one.name}"${one.nearest === null ? '' : `, nearest "${one.nearest}"`} (${at})`)
      if (one.question !== '') push(`        ${one.question}`, 'dim')
    }
  } else {
    push('  alignment', 'plain')
    rows.push(unread(alignment))
  }
  const score = review.score
  if (score.kind === 'report') {
    push(`  score${score.data.source === '' ? '' : ` · ${score.data.source}`}`)
    for (const row of score.data.rows) {
      push(`      ${row.criterion}: ${row.shown}`)
      for (const one of row.evidence) push(`        ${one}`, 'dim')
    }
    for (const question of score.data.questions) push(`      ? ${question}`)
  } else {
    push('  score', 'plain')
    rows.push(unread(score))
  }

  return rows
}

/** The review for the model: the same rows as the pane, as one Markdown note. */
export function reviewMarkdown(review: Review): string {
  const lines = [
    '# yidam review',
    '',
    `Read from \`yidam ... --format json\` reports at \`${review.root}\`. Every verdict below is the CLI's own; the two advisory reports never gate.`,
    '',
  ]
  const rows = reviewRows(review)
  rows.forEach((row, at) => {
    if (row.tone === 'head' && at > 1) lines.push('', `## ${row.text}`, '')
    else if (at < 2) lines.push(at === 0 ? `**${row.text}**` : row.text)
    else lines.push(row.text.startsWith('  ') ? `- ${row.text.trim()}` : row.text)
  })
  return lines.join('\n')
}

/** One line for the person: what each section came to. */
export function summaryLine(review: Review): string {
  const parts: string[] = []
  // The pane's own words: a refusal is the CLI declining, not a report gone unread.
  const gate = (name: string, outcome: Outcome<{ passed: boolean }>) =>
    `${name} ${outcome.kind === 'report' ? (outcome.data.passed ? 'passed' : 'failed') : outcome.kind === 'refused' ? 'declined' : 'not read'}`
  if (review.commits.kind === 'report') parts.push(count(review.commits.data.total, 'commit'))
  if (review.delta.kind === 'report') parts.push(`${count(review.delta.data.nodes.length, 'node')} changed`)
  parts.push(gate('graph-check', review.graph), gate('lint', review.lint))
  // Outside a corpus `regen --check` still answers; its count is said, not a verdict no CI holds.
  parts.push(review.regen.kind === 'report' && !review.hasCorpus ? `regen ${regenFound(review.regen.data)}` : gate('regen', review.regen))
  const range = review.range === null ? 'no range' : shortRange(review.range)
  const where = review.hasCorpus ? '' : ' (no .yidam/ here)'
  return `yidam review of ${range}: ${parts.join(', ')}${where}. The pane holds the rest.`
}
