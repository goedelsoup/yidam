/**
 * The finding records a node carries, kept out of what the node says.
 *
 * `yidam propose` and a reader's `doubt` (RFC-0088) write records under a top-level `yidam:`
 * key — in a node, which is YAML, or in a catalog entry's frontmatter. A record's `detail` is
 * the gate's sentence about the node, or a reader's question about it; it is not something the
 * node says. A scanner that reads the file's text cannot tell, so it reads through
 * `maskFindings` first.
 *
 * Until #2378 only the CLI had this. A REGEN block quoted in a `detail` was a block to
 * `scanMarkers`, and `updateRegen` wrote a value into the record's words — after which the
 * record no longer answered to its id, a hash of its check and its `detail`.
 */

import { splitInclusive } from './markdown.ts'
import { trim, trimEnd } from './text.ts'

/** The top-level key the records sit under. */
export const FINDINGS_CONTAINER = 'yidam'

function isFence(line: string): boolean {
  return trimEnd(line) === '---'
}

/**
 * Index range of a document's YAML: the frontmatter, or the whole text when it opens no
 * header. `null` for a header that opens and never closes. The fence rule is the CLI parser's
 * (`yidam_core::frontmatter` in the Rust SDK).
 */
function yamlRegion(text: string): [number, number] | null {
  let trimmedAt = 0
  while (trimmedAt < text.length && text[trimmedAt] === '\n') trimmedAt++
  const rest = text.slice(trimmedAt)
  const first = rest.indexOf('\n')
  if (first === -1 || !isFence(rest.slice(0, first))) return [0, text.length]
  const yamlOffset = first + 1
  let at = yamlOffset
  while (at < rest.length) {
    const newline = rest.indexOf('\n', at)
    const lineEnd = newline === -1 ? rest.length : newline
    if (isFence(rest.slice(at, lineEnd))) return [trimmedAt + yamlOffset, trimmedAt + at]
    at = lineEnd + 1
  }
  return null
}

/**
 * Whether `line` opens a top-level `yidam:` block: the key followed by nothing, a comment or a
 * flow mapping. `yidam: a tool for…` is a sentence.
 */
function opensBlock(line: string): boolean {
  const key = FINDINGS_CONTAINER + ':'
  if (!line.startsWith(key)) return false
  const rest = trim(line.slice(key.length))
  return rest === '' || rest.startsWith('{') || rest.startsWith('#')
}

/**
 * `text` with its top-level `yidam:` block blanked to spaces, every index kept.
 *
 * What a whole-text reader of a node reads instead of the node's text (#2378). Pass a node
 * file's text through this before `scanMarkers` or `parseMarkers`; write with
 * `updateNodeRegen`, which masks for you.
 *
 * Each UTF-16 code unit of the block becomes one space — one *index unit*, which is a byte in
 * the Rust SDK and a code point in the Python one — and line endings are kept, a `\r`
 * included. The block is found as text, not parsed. A header that never closes is read as
 * YAML whole. A comment at column zero does not end the block; any other non-blank line at
 * column zero does.
 */
export function maskFindings(text: string): string {
  const key = FINDINGS_CONTAINER + ':'
  let found = false
  for (let i = text.indexOf(key); i !== -1; i = text.indexOf(key, i + 1)) {
    if (i === 0 || text[i - 1] === '\n') {
      found = true
      break
    }
  }
  if (!found) return text
  const [start, end] = yamlRegion(text) ?? [0, text.length]
  let out = text.slice(0, start)
  let inside = false
  for (const raw of splitInclusive(text.slice(start, end))) {
    let cut = raw.length
    while (cut > 0 && (raw[cut - 1] === '\n' || raw[cut - 1] === '\r')) cut--
    const line = raw.slice(0, cut)
    const nl = raw.slice(cut)
    const topLevel =
      trim(line) !== '' && !line.startsWith(' ') && !line.startsWith('\t') && !line.startsWith('#')
    if (inside && topLevel) inside = false
    if (!inside && opensBlock(line)) inside = true
    out += inside ? ' '.repeat(line.length) + nl : raw
  }
  return out + text.slice(end)
}
