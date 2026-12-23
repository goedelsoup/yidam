/**
 * The repairs a lint report carries, as edits an editor can offer.
 *
 * `yidam lint` decides which findings have one correct repair and what it is (#2539). Nothing
 * here decides either. This module turns the report's byte offsets into columns, and refuses
 * whatever the text no longer agrees with.
 *
 * `code_actions` and `quickfix` in `yidam/cli/src/cmd/lsp.rs` offer the same repairs with the
 * same titles on the same lines. The difference is the text: the language server lints the
 * unsaved buffer, and this extension only has a report about the file on disk. So an edit is
 * tied to the whole line it was computed over, and is offered only where the buffer still
 * holds that line.
 *
 * No `vscode` import: what is offered is decided here, and `extension.ts` only wraps it.
 */

import * as fs from 'node:fs/promises'
import * as path from 'node:path'

import type { Finding } from './diagnostics.ts'
import type { ReportedFix } from './reports.ts'

/** One replacement inside one line, in an editor's units. */
export interface Edit {
  /** Repo-relative, as the report gives it. */
  path: string
  /** 1-based, as a finding's is. */
  line: number
  /** UTF-16 columns, the end excluded. */
  start: number
  end: number
  /** What the range held when lint read it. */
  found: string
  replacement: string
  /** The whole line it was in, without its ending. */
  was: string
}

export interface QuickFix {
  title: string
  finding: Finding
  /** Made together or not at all. */
  edits: Edit[]
}

/** 0-based, the way an editor gives a selection. */
export interface Asked {
  start: { line: number }
  end: { line: number; character: number }
}

/** The text of a repo-relative file as lint read it, or null when that cannot be known. */
export type ReadLinted = (file: string) => Promise<string | null>

/**
 * How far a file's change time can lag `Date.now()`, in milliseconds.
 *
 * Linux stamps files from a clock that moves once a tick, which is 10 ms at the slowest. A file
 * written just after the lint began can so carry a time from just before it. Twice a tick, and
 * far less than the debounce between a save and its lint.
 */
export const CLOCK_LAG = 20

/**
 * Read files as a lint started at `since` read them.
 *
 * The report says what each range held and not what the rest of its line did, so the line has to
 * be read again. A file written meanwhile can hold the same text on a different line: `key: 1`
 * and `old: 1` agree about the `1`. So `found` does not replace this check. `ctime` rather than
 * `mtime`, because a file moved into place keeps an old `mtime`. It is asked after the read, so
 * an unchanged answer covers the read as well.
 *
 * A file that a link leads out of the repository is somebody else's, and `--fix` refuses it.
 */
export function diskAt(root: string, since: number): ReadLinted {
  return async (file) => {
    try {
      const real = await fs.realpath(path.join(root, file))
      const inside = path.relative(await fs.realpath(root), real)
      if (inside === '..' || inside.startsWith(`..${path.sep}`) || path.isAbsolute(inside)) {
        return null
      }
      const bytes = await fs.readFile(real)
      if ((await fs.stat(real)).ctimeMs >= since - CLOCK_LAG) return null
      return new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(bytes)
    } catch {
      return null
    }
  }
}

/** The UTF-16 column of a UTF-8 offset into `line`, or null inside a character or past the end. */
export function columnOf(line: string, byte: number): number | null {
  let bytes = 0
  let column = 0
  for (const ch of line) {
    if (bytes >= byte) break
    bytes += Buffer.byteLength(ch)
    column += ch.length
  }
  return bytes === byte ? column : null
}

const BOM = '\uFEFF'

/** One reported edit placed in the text lint read, or null where it does not fit. */
function place(fix: ReportedFix[number], text: string): Edit | null {
  // An editor ends a line at a lone CR and the CLI does not, so their line numbers differ.
  if (/\r(?!\n)/.test(text)) return null
  const { start, end } = fix.range
  const raw = text.split('\n')[start.line - 1]
  if (raw === undefined || end.line !== start.line) return null
  // The CLI counts a byte order mark as three bytes of line 1. An editor does not show it.
  const mark = start.line === 1 && raw.startsWith(BOM) ? BOM : ''
  const was = raw.slice(mark.length).replace(/\r$/, '')
  const from = columnOf(was, start.byte - Buffer.byteLength(mark))
  const to = columnOf(was, end.byte - Buffer.byteLength(mark))
  if (from === null || to === null || to < from) return null
  if (was.slice(from, to) !== fix.found) return null
  return {
    path: fix.path,
    line: start.line,
    start: from,
    end: to,
    found: fix.found,
    replacement: fix.replacement,
    was,
  }
}

const same = (a: Edit, b: Edit): boolean =>
  a.path === b.path &&
  a.line === b.line &&
  a.start === b.start &&
  a.end === b.end &&
  a.replacement === b.replacement

/** Whether two edits share text or start at the same place, as `touches` in `fix.rs` asks. */
const collide = (a: Edit, b: Edit): boolean =>
  a.path === b.path &&
  a.line === b.line &&
  (a.start === b.start || (a.start < b.end && b.start < a.end))

/** Every edit of one repair, or null when any of them cannot be placed. */
async function placeAll(fix: ReportedFix, read: ReadLinted): Promise<Edit[] | null> {
  const edits: Edit[] = []
  for (const reported of fix) {
    const text = await read(reported.path)
    const edit = text === null ? null : place(reported, text)
    if (!edit) return null
    if (edits.some((e) => same(e, edit))) continue
    if (edits.some((e) => collide(e, edit))) return null
    edits.push(edit)
  }
  return edits.length > 0 ? edits : null
}

/**
 * Attach to each finding the edits that can be offered for it.
 *
 * A binary older than the `fix` field reports none, so its findings come back as they were.
 */
export async function withEdits(findings: Finding[], read: ReadLinted): Promise<Finding[]> {
  const files = new Map<string, Promise<string | null>>()
  const once: ReadLinted = (file) => {
    const text = files.get(file) ?? read(file)
    files.set(file, text)
    return text
  }
  return Promise.all(
    findings.map(async (f) => {
      const edits = f.fix ? await placeAll(f.fix, once) : null
      return edits ? { ...f, edits } : f
    }),
  )
}

/**
 * The quick fixes for the lines asked about.
 *
 * A finding's line is a guess at where to point, so the line an edit is on counts as well. A
 * selection of whole lines ends at column 0 of the line after them, which is not one of them.
 *
 * `isHere` says whether a repo-relative path is the document asked about. `lineText` reads a
 * 1-based line as the editor holds it now, unsaved changes included.
 */
export async function quickFixes(
  findings: Finding[],
  asked: Asked,
  isHere: (file: string) => boolean,
  lineText: (file: string, line: number) => Promise<string | undefined>,
): Promise<QuickFix[]> {
  const first = asked.start.line + 1
  const whole = asked.end.line > asked.start.line && asked.end.character === 0
  const last = asked.end.line + (whole ? 0 : 1)
  const on = (file: string, line: number) => line >= first && line <= last && isHere(file)

  const out: QuickFix[] = []
  for (const finding of findings) {
    const edits = finding.edits
    if (!edits) continue
    if (!on(finding.file, finding.line) && !edits.some((e) => on(e.path, e.line))) continue
    const now = await Promise.all(edits.map((e) => lineText(e.path, e.line)))
    if (edits.some((e, i) => now[i] !== e.was)) continue
    const said = edits.map((e) => `\`${e.found}\` → \`${e.replacement}\``).join(', ')
    out.push({ title: `Fix ${finding.code}: ${said}`, finding, edits })
  }
  return out
}
