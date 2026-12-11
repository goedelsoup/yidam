// The process boundary. Every child this module starts is started in this file,
// and every `yidam` argv it can start is a row of COMMANDS.
//
// The rule it keeps (RFC-0016): TypeScript computes affordances, the CLI
// computes verdicts. Nothing here decides whether a corpus passes; it hands
// back what a report said, or the CLI's own sentence for why it said nothing.

import type { EngineInterface } from 'claude-code'
import type { Outcome } from '../types'

/** The nouns of `$` this module's helpers reach. */
export type Engine = Pick<EngineInterface, 'process' | 'fs' | 'vcs'>

/** The report contract's major version this module reads. */
export const SUPPORTED_FORMAT_VERSION = '1'

/** How long one report may take before it is given up on. */
const REPORT_TIMEOUT_MS = 120_000

type Command = {
  /** The subcommand and its flags, as string literals. */
  readonly argv: readonly string[]
  /** Whether a range follows `argv`: it must, it may, or it never does. */
  readonly range: 'required' | 'optional' | 'none'
  /** The report fields the module reads. A report lacking one's first segment is not read. */
  readonly reads: readonly string[]
}

/**
 * Every `yidam` invocation the module makes. All of them only read: none carries
 * `--record`, `--bless` or another write flag, and `regen` is only ever run
 * as `regen --check`.
 *
 * One row per line, `argv` and `reads` as string-literal arrays: a gate in the
 * yidam repository reads this table as text.
 */
export const COMMANDS = {
  log: { argv: ['log'], range: 'required', reads: ['total', 'epistemic', 'operational', 'entries[].short', 'entries[].kind', 'entries[].verb', 'entries[].subject'] },
  diff: { argv: ['diff'], range: 'required', reads: ['nodes[].node', 'nodes[].status', 'nodes[].label', 'nodes[].claims_changed', 'edges[].status', 'edges[].from', 'edges[].relationship', 'edges[].to', 'edges[].claims_changed'] },
  graph: { argv: ['graph-check'], range: 'none', reads: ['passed', 'corpus_empty', 'nodes_with_issues[].node', 'nodes_with_issues[].issues', 'classes_with_issues[].node', 'classes_with_issues[].issues'] },
  lint: { argv: ['lint', '--commits', '--range'], range: 'required', reads: ['gate.passed', 'gate.new_violations', 'gate.baselined_violations', 'checks[].id', 'checks[].title', 'checks[].violations[].node', 'checks[].violations[].detail', 'checks[].violations[].severity', 'checks[].violations[].in_baseline'] },
  regen: { argv: ['regen', '--check'], range: 'none', reads: ['passed', 'stale[].file', 'stale[].generator', 'unclaimed[].file', 'unclaimed[].generator'] },
  alignment: { argv: ['check-diff'], range: 'optional', reads: ['introduced', 'aligned', 'findings[].concept', 'findings[].name', 'findings[].nearest', 'findings[].file', 'findings[].span.line', 'findings[].question'] },
  score: { argv: ['score'], range: 'required', reads: ['score.source', 'score.rows[].criterion', 'score.rows[].reading', 'score.rows[].evidence', 'score.questions'] },
  cycle: { argv: ['cycle'], range: 'none', reads: ['owed[].state', 'stale_steps', 'in_flight', 'blocking', 'next[].act', 'next[].why'] },
} as const satisfies Record<string, Command>

export type CommandId = keyof typeof COMMANDS

/** A parsed report, envelope included. */
export type Report = Record<string, unknown>

/** Where reports are read: a repository root, and the binary that reads it. */
export type Target = { root: string; bin: string; hasCorpus: boolean }

function join(root: string, rest: string): string {
  return root.endsWith('/') ? root + rest : `${root}/${rest}`
}

async function exists($: Engine, path: string): Promise<boolean> {
  try {
    return await $.fs.exists(path)
  } catch {
    return false
  }
}

/**
 * The binary for `root`: the repository's own pin at `.yidam/bin/yidam` when
 * it has one, else `yidam` on PATH. The order the scaffold's own hook line
 * (`PATH=".yidam/bin:$PATH"`) and the editor extension use.
 */
export async function resolveTarget($: Engine, root: string): Promise<Target> {
  const pinned = join(root, '.yidam/bin/yidam')
  const [hasPin, hasCorpus] = await Promise.all([exists($, pinned), exists($, join(root, '.yidam'))])
  return { root, bin: hasPin ? pinned : 'yidam', hasCorpus }
}

function firstLine(text: string): string {
  const line = text.split('\n').find(l => l.trim() !== '')
  return line === undefined ? '' : line.trim()
}

/** The CLI's own refusal: the first line of what follows `Error: ` on stderr. */
export function refusalOf(stderr: string): string | null {
  const line = stderr.split('\n').find(l => l.startsWith('Error: '))
  return line === undefined ? null : line.slice('Error: '.length).trim()
}

function majorOf(version: unknown): string | null {
  return typeof version === 'string' && version !== '' ? (version.split('.')[0] ?? null) : null
}

function parse(stdout: string): Report | null {
  if (stdout.trim() === '') return null
  try {
    const value: unknown = JSON.parse(stdout)
    return typeof value === 'object' && value !== null && !Array.isArray(value) ? (value as Report) : null
  } catch {
    return null
  }
}

/**
 * Runs one row of COMMANDS with `--format json` and reads the report.
 *
 * It never throws. A readable report is a `report` whatever the exit code: a
 * failed gate exits 1 with its report on stdout, and that is a verdict. Only
 * when stdout holds no report is stderr read, for the CLI's refusal or for
 * clap's complaint about a flag an older binary does not have.
 */
export async function runReport($: Engine, at: Target, id: CommandId, range: string | null): Promise<Outcome<Report>> {
  const command: Command = COMMANDS[id]
  const name = command.argv[0] ?? id
  if (command.range === 'required' && range === null) {
    return { kind: 'refused', why: 'no range to read; name one, such as main..HEAD' }
  }
  const tail = command.range !== 'none' && range !== null ? [range] : []
  const argv = [at.bin, ...command.argv, ...tail, '--format', 'json']

  let ran
  try {
    ran = await $.process.run(argv, { cwd: at.root, timeoutMs: REPORT_TIMEOUT_MS })
  } catch (error) {
    const why = error instanceof Error ? firstLine(error.message) : 'the process could not be run'
    return { kind: 'unreadable', why: `\`yidam ${name}\` did not run: ${why}` }
  }

  const report = ran.isStdoutTruncated ? null : parse(ran.stdout)
  if (report === null) {
    if (ran.isStdoutTruncated) return { kind: 'unreadable', why: `\`yidam ${name}\` wrote more than this plugin reads` }
    const refusal = refusalOf(ran.stderr)
    if (refusal !== null) return { kind: 'refused', why: refusal }
    const complaint = firstLine(ran.stderr)
    if (/unexpected argument '--format'/.test(ran.stderr)) {
      return { kind: 'unreadable', why: `this yidam predates \`${name} --format json\`; update the binary (${at.bin})` }
    }
    if (/unrecognized subcommand/.test(ran.stderr)) {
      return { kind: 'unreadable', why: `this yidam has no \`${name}\` command; update the binary (${at.bin})` }
    }
    return { kind: 'unreadable', why: complaint !== '' ? complaint : `\`yidam ${name}\` exited ${ran.exitCode} with no report` }
  }

  const major = majorOf(report['format_version'])
  if (major !== SUPPORTED_FORMAT_VERSION) {
    const said = typeof report['format_version'] === 'string' ? report['format_version'] : 'none'
    return {
      kind: 'unreadable',
      why: `\`yidam ${name}\` answered report format ${said}; this plugin reads format ${SUPPORTED_FORMAT_VERSION}, so the plugin and the binary (${at.bin}) are out of step`,
    }
  }
  for (const path of command.reads) {
    const field = path.split(/[.[]/)[0] ?? path
    if (!(field in report)) {
      return { kind: 'unreadable', why: `\`yidam ${name}\` answered no \`${field}\`; the binary (${at.bin}) is older than this plugin` }
    }
  }
  return { kind: 'report', exitCode: ran.exitCode, data: report }
}

/**
 * Where HEAD left the first of `refs` that names a commit, by `git
 * merge-base`. A report over `<that>..HEAD` then reads this branch's own
 * work, however far the mainline has moved since.
 */
export async function mergeBase($: Engine, root: string, refs: readonly string[]): Promise<{ ref: string; sha: string } | null> {
  for (const ref of refs) {
    try {
      const ran = await $.process.run(['git', '-C', root, 'merge-base', ref, 'HEAD'], { cwd: root, timeoutMs: 15_000 })
      const sha = ran.stdout.trim()
      if (ran.exitCode === 0 && /^[0-9a-f]{7,64}$/.test(sha)) return { ref, sha }
    } catch {
      // The next ref may still name a commit.
    }
  }
  return null
}
