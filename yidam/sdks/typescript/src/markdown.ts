/**
 * Telling what a node *says* from what it *shows* — the Rust SDK's `markdown` module.
 *
 * Not exported from the package: it is graded through `updateNodeRegen`, which reads a node
 * through it (#2378). Masking rather than stripping, so every index survives; here an index is
 * a UTF-16 code unit, so one unit blanks to one space.
 */

import { trim } from './text.ts'

/** Rust's `split_inclusive('\n')`: each line with its `\n`, and no empty last piece. */
export function splitInclusive(text: string): string[] {
  const out: string[] = []
  let start = 0
  while (start < text.length) {
    const nl = text.indexOf('\n', start)
    if (nl === -1) {
      out.push(text.slice(start))
      break
    }
    out.push(text.slice(start, nl + 1))
    start = nl + 1
  }
  return out
}

/** Blank the contents of `` `…` `` pairs on one line. An unmatched backtick masks nothing. */
export function maskCodeSpans(line: string): string {
  const ticks: number[] = []
  for (let i = 0; i < line.length; i++) if (line[i] === '`') ticks.push(i)
  let out = ''
  let cursor = 0
  for (let k = 0; k + 1 < ticks.length; k += 2) {
    const open = ticks[k]
    const close = ticks[k + 1]
    out += line.slice(cursor, open + 1) + ' '.repeat(close - open - 1) + '`'
    cursor = close + 1
  }
  return out + line.slice(cursor)
}

/** `line` with each tab taken to the next multiple of four columns, as CommonMark counts them. */
function expandTabs(line: string): string {
  let out = ''
  for (const c of line) out += c === '\t' ? ' '.repeat(4 - (out.length % 4)) : c
  return out
}

/** How many spaces `text` starts with. */
function indent(text: string): number {
  let n = 0
  while (text[n] === ' ') n++
  return n
}

/** The run of backticks or tildes `text` starts with: its character, its length and the rest. */
function fenceRun(text: string): [string, number, string] {
  const trimmed = trim(text)
  const mark = trimmed.charAt(0)
  if (mark !== '`' && mark !== '~') return ['', 0, trimmed]
  let length = 1
  while (trimmed[length] === mark) length++
  return [mark, length, trimmed.slice(length)]
}

function opens(text: string): boolean {
  const [mark, length, rest] = fenceRun(text)
  return length >= 3 && !(mark === '`' && rest.includes('`'))
}

/**
 * Which lines belong to a fenced block: the Rust SDK's `Fences`, which says what it leaves out
 * (#3085, #3137). Give it every line in order.
 */
class Fences {
  /** The column each open list item's text starts at, outermost first. */
  private items: number[] = []
  /** The fence that opened the block this is inside, and the deepest column one closes it at. */
  private open: { mark: string; length: number; deepest: number } | null = null
  /** Where the indented code that a marker's line started is indented to. */
  private code: number | null = null

  shows(raw: string): boolean {
    const line = expandTabs(raw)
    let column = indent(line)
    let text = line.slice(column)
    if (trim(text) === '') return this.open !== null
    while (this.items.length > 0 && column < this.items[this.items.length - 1]) {
      this.items.pop()
      this.open = null
    }
    if (this.open !== null) {
      const { mark, length, deepest } = this.open
      const [m, n, rest] = fenceRun(text)
      if (m === mark && n >= length && rest === '' && column <= deepest) this.open = null
      return true
    }
    if (this.code !== null && column >= this.code) return false
    this.code = null
    let deepest = Infinity
    for (;;) {
      const width = /^(?:[-+*]|[0-9]{1,9}[.)])/.exec(text)?.[0].length ?? 0
      const after = text.slice(width)
      if (width === 0 || !(after.startsWith(' ') || trim(after) === '')) break
      const gap = indent(after)
      const rest = after.slice(gap)
      if (gap > 4 || trim(rest) === '') {
        const item = column + width + 1
        this.items.push(item)
        this.code = opens(rest) ? item + 4 : null
        return false
      }
      column += width + gap
      this.items.push(column)
      deepest = column + 3
      text = rest
    }
    if (opens(text)) {
      const [mark, length] = fenceRun(text)
      this.open = { mark, length, deepest }
    }
    return this.open !== null
  }
}

/** Blank fenced blocks whole, delimiters included, and inline code spans' contents. */
export function maskCode(text: string): string {
  let out = ''
  const fences = new Fences()
  for (const raw of splitInclusive(text)) {
    const [line, nl] = raw.endsWith('\n') ? [raw.slice(0, -1), '\n'] : [raw, '']
    out += fences.shows(line) ? ' '.repeat(line.length) : maskCodeSpans(line)
    out += nl
  }
  return out
}
