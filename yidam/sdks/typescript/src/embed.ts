/**
 * One canonical embed text, and the reason there has to be exactly one.
 *
 * An index is built out of a string per node, and *which* string is a judgement: a label, the
 * prose the class declared, the identifiers a query is actually typed in, the names of the
 * things this node points at. Two implementations of that judgement over one corpus produce two
 * different vector spaces from the same weights, and nothing about either looks wrong.
 *
 * That is not hypothetical. RFC-0007 was filed about two assemblers over one corpus — this
 * repository's, composing `label · description · Related: <stems>.`, and a downstream consumer's,
 * composing `label · description · class · <curated meta>` because the SDK shipped no opinion and
 * it had to invent one. Each was reasonable. Neither could be compared to the other, because
 * neither was written down anywhere both could read.
 *
 * So the assembler is a parity function, held to a shared fixture, and `composeEmbedText` is it.
 * See the Rust reference's `embed.rs` for the full argument: the three field lists and who
 * decides them, why `retrievable` is a third axis and not prose, why the union runs one way, and
 * why absent means false.
 */
import { readAliases } from './alias.ts'
import type { CorpusInstance, CorpusLink } from './corpus.ts'
import { proseOf } from './prose.ts'
import { trim, trimEnd } from './text.ts'

/**
 * What one class declared about which of its fields belong in an embedding.
 *
 * A named shape rather than three positional arrays, because the three lists are not
 * interchangeable and a caller passing them in the wrong order would type-check. It is also what
 * makes the *union* impossible to forget — the mistake `embed` made for as long as it asked
 * `prose` alone, and missed every flagged identifier in the corpus.
 */
export interface EmbedFields {
  /** Top-level keys that carry prose, in the order the caller resolved them. */
  prose_keys: string[]
  /** Property names the class flagged `prose: true`, in declaration order. */
  prose_properties: string[]
  /** Property names the class flagged `retrievable: true`, in declaration order. */
  retrievable_properties: string[]
  /**
   * Property names the class listed in `alias_properties:`, in declaration order. Their values
   * are read by `readAliases` after the node's own `aliases:`.
   */
  alias_properties: string[]
}

/**
 * Everything this node says that belongs in its embedding: its prose, then the properties flagged
 * `retrievable` that prose did not already carry.
 *
 * Keys come back qualified the way `proseOf` qualifies them — `properties.units`. That
 * qualification is also what makes the de-duplication exact rather than a guess: a property
 * flagged both `prose` and `retrievable` arrives under one key from both sides and is emitted
 * once, while a top-level `parameter` and a property `parameter` stay two things.
 */
export function embedOf(
  inst: CorpusInstance,
  fields: EmbedFields,
): [string, string][] {
  const out = proseOf(inst, fields.prose_keys, fields.prose_properties)
  const already = new Set(out.map(([k]) => k))

  for (const name of fields.retrievable_properties) {
    const key = `properties.${name}`
    if (already.has(key)) continue
    const value = inst.properties?.[name]
    if (typeof value === 'string' && trim(value) !== '') out.push([key, value])
  }

  return out
}

/**
 * The file stem of a link target, with hyphens read as spaces.
 *
 * **Written out rather than taken from the platform's path type**, and that is the fix rather
 * than a style preference. The Rust reference reached this through `Path::file_stem`, which
 * splits on `\` as well as `/` when the target happens to be compiled for Windows — so the same
 * corpus composed two different strings depending on where the binary was built, and no fixture
 * could have said which was right. The rule is four lines and belongs where all three languages
 * can read it:
 *
 * 1. the segment after the last `/`, ignoring a trailing one;
 * 2. never `.` or `..`, which name a directory and not a node;
 * 3. cut at the last `.` that is not the first character, so `plan.v2.yml` is `plan.v2` and a
 *    dotfile keeps its name;
 * 4. `-` reads as a space, because `lower-canyon` is two words to an embedder and one token to
 *    nobody.
 */
function linkStem(target: string): string | null {
  const trimmed = target.replace(/\/+$/u, '')
  const name = trimmed.slice(trimmed.lastIndexOf('/') + 1)
  if (name === '' || name === '.' || name === '..') return null

  const dot = name.lastIndexOf('.')
  const stem = dot > 0 ? name.slice(0, dot) : name
  return stem.replaceAll('-', ' ')
}

/**
 * The names of the things this node points at, in the order it wrote them.
 *
 * A class definition is not one of them. `.ont.yml` is the contract an instance is written
 * *under*, not a thing it relates to, and every instance of a class carries the same one — so
 * admitting it would add one constant phrase to every vector in the class and distinguish
 * nothing.
 */
function related(links: CorpusLink[]): string[] {
  const out: string[] = []
  for (const link of links) {
    if (link.target === null || link.target.endsWith('.ont.yml')) continue
    const stem = linkStem(link.target)
    if (stem !== null) out.push(stem)
  }
  return out
}

/**
 * Compose the text this node is embedded as.
 *
 * Four parts, joined by a single space, each omitted when it is empty:
 *
 * 1. the node's `label`;
 * 2. `(also <names>)`, the names `readAliases` returns, joined by `; `;
 * 3. everything `embedOf` returns, each value trimmed at the end and joined by newlines;
 * 4. `Related: <names>.` over the link targets.
 *
 * The other names sit beside the label because they are its peers (RFC-0076 §6). Each is
 * written as the node wrote it, so a node declaring no alias composes exactly what it did
 * before. `splitPassages` leads every passage with the label alone, so the phrase opens the
 * body and only the first passage carries it.
 *
 * **A class's own aliases are not in the text, for the reason the class is not.** Every member
 * would carry the same phrase, which distinguishes none of them. They resolve a `class`
 * argument instead.
 *
 * **The class is not in the text, and that is a decision rather than an omission.** It is a
 * column beside the vector, where a filter can use it exactly; folded into the text it would put
 * one identical phrase in every vector of a class, which pulls the whole class toward one point
 * and distinguishes no member of it from any other. The consumer RFC-0007 was filed about folded
 * it in, which is one of the two places the two assemblers disagreed.
 */
export function composeEmbedText(
  inst: CorpusInstance,
  fields: EmbedFields,
): string {
  const parts: string[] = []

  if (inst.label !== null && inst.label !== '') parts.push(inst.label)

  const aliases = readAliases(inst, fields.alias_properties)
  if (aliases.length > 0) parts.push(`(also ${aliases.map((a) => a.name).join('; ')})`)

  const said = embedOf(inst, fields)
    .map(([, v]) => trimEnd(v))
    .join('\n')
  if (said !== '') parts.push(said)

  const names = related(inst.links ?? [])
  if (names.length > 0) parts.push(`Related: ${names.join(', ')}.`)

  return parts.join(' ')
}

/**
 * How many characters a passage may hold, label included. See the Rust reference's
 * `PASSAGE_MAX_CHARS` for why the budget is in characters and why 1,200.
 */
export const PASSAGE_MAX_CHARS = 1200

/** Two characters only, so three languages agree on what a cut is. */
function isCut(c: string): boolean {
  return c === ' ' || c === '\t'
}

function cut(chars: string[], room: number): [string[], string[]] {
  if (chars.length <= room) return [chars, []]
  for (let j = room; j >= 1; j--) {
    if (isCut(chars[j]!)) return [chars.slice(0, j), chars.slice(j + 1)]
  }
  return [chars.slice(0, room), chars.slice(room)]
}

/**
 * Split a composed embed text into passages no longer than `maxChars`, each led by the label.
 *
 * RFC-0060 §2.1; see the Rust reference's `split_passages` for the argument. A text that fits
 * comes back whole. A text that does not begin with `label` and a space is read as having no
 * label. Lengths are counted in code points, never UTF-16 units, so a character outside the
 * Basic Multilingual Plane counts once here as it does in Rust and Python.
 */
export function splitPassages(
  label: string,
  text: string,
  maxChars: number,
): string[] {
  if (Array.from(text).length <= maxChars) return [text]

  let body: string
  if (label !== '' && text === label) {
    body = ''
  } else if (label !== '' && text.startsWith(label + ' ')) {
    body = text.slice(label.length + 1)
  } else {
    label = ''
    body = text
  }

  const half = Math.floor(maxChars / 2)
  if (Array.from(label).length + 1 > maxChars - half) {
    label = cut(Array.from(label), half)[0].join('').replace(/[ \t]+$/, '')
  }
  const prefix = label === '' ? '' : `${label} `
  const room = Math.max(maxChars - Array.from(prefix).length, 1)

  const i = body.lastIndexOf(' Related: ')
  const lines =
    i >= 0 && !body.slice(i).includes('\n')
      ? [...body.slice(0, i).split('\n'), body.slice(i + 1)]
      : body.split('\n')

  const pieces: string[] = []
  for (const line of lines) {
    let rest = Array.from(line)
    if (rest.every(isCut)) continue
    while (rest.length > 0) {
      const [head, tail] = cut(rest, room)
      if (head.length > 0) pieces.push(head.join(''))
      rest = tail
    }
  }

  const passages: string[] = []
  let current: string[] = []
  let currentLen = 0
  for (const piece of pieces) {
    const n = Array.from(piece).length
    if (currentLen > 0 && currentLen + 1 + n > room) {
      passages.push(prefix + current.join('\n'))
      current = []
      currentLen = 0
    }
    if (currentLen > 0) currentLen += 1
    current.push(piece)
    currentLen += n
  }
  if (currentLen > 0) passages.push(prefix + current.join('\n'))

  return passages.length > 0 ? passages : [label]
}
