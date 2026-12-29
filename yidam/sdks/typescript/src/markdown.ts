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

/** The run of backticks or tildes `line` starts with: its character, its length and the rest. */
function fenceRun(line: string): [string, number, string] {
  const trimmed = trim(line)
  const mark = trimmed.charAt(0)
  if (mark !== '`' && mark !== '~') return ['', 0, trimmed]
  let length = 1
  while (trimmed[length] === mark) length++
  return [mark, length, trimmed.slice(length)]
}

/**
 * Blank fenced blocks whole, delimiters included, and inline code spans' contents.
 *
 * A block closes at a fence of its own character, at least as long, with nothing after it: the
 * Rust SDK's `Fences`, which says what it leaves out (#3085).
 */
export function maskCode(text: string): string {
  let out = ''
  // The character and length of the fence that opened the block this is inside.
  let fence: { mark: string; length: number } | null = null
  for (const raw of splitInclusive(text)) {
    const [line, nl] = raw.endsWith('\n') ? [raw.slice(0, -1), '\n'] : [raw, '']
    const [mark, length, rest] = fenceRun(line)
    if (fence !== null) {
      if (mark === fence.mark && length >= fence.length && rest === '') fence = null
      out += ' '.repeat(line.length)
    } else if (length >= 3 && !(mark === '`' && rest.includes('`'))) {
      fence = { mark, length }
      out += ' '.repeat(line.length)
    } else {
      out += maskCodeSpans(line)
    }
    out += nl
  }
  return out
}
