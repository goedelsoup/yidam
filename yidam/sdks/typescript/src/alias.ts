/**
 * The other names a node or a class declares (RFC-0076).
 *
 * `aliases:` lists a node's other spellings, and a class may name properties whose values are
 * names too, in `alias_properties:`. This module reads both into one list, each name exactly as
 * written. It does not judge: an entry that cannot be read is dropped, and whether two good
 * entries collide, and how two names are compared, is the caller's question.
 */
import type { CorpusInstance } from './corpus.ts'
import { isWhiteSpace } from './text.ts'

/** What kind of other name an entry is, when it says. */
export type AliasKind = 'former' | 'abbreviation'

const KINDS: readonly AliasKind[] = ['former', 'abbreviation']

/** One other name, as written, with where it came from. */
export interface Alias {
  /** The spelling, exactly as the entry wrote it. */
  name: string
  /** The entry's `kind:`, if it wrote one. */
  kind: AliasKind | null
  /** The `alias_properties:` property the name was read from, or `null` for `aliases:`. */
  property: string | null
}

function isRecord(v: unknown): v is Record<string, unknown> {
  return typeof v === 'object' && v !== null && !Array.isArray(v)
}

/** Whether `name` is empty or `White_Space` alone: such an entry is dropped. */
function blank(name: string): boolean {
  for (const ch of name) if (!isWhiteSpace(ch.codePointAt(0) as number)) return false
  return true
}

function named(name: string, kind: AliasKind | null, property: string | null): Alias | null {
  return blank(name) ? null : { name, kind, property }
}

function entry(v: unknown): Alias | null {
  if (typeof v === 'string') return named(v, null, null)
  if (!isRecord(v)) return null
  for (const k of Object.keys(v)) if (k !== 'name' && k !== 'kind') return null
  let kind: AliasKind | null = null
  if (v.kind !== undefined && v.kind !== null) {
    if (typeof v.kind !== 'string' || !KINDS.includes(v.kind as AliasKind)) return null
    kind = v.kind as AliasKind
  }
  return typeof v.name === 'string' ? named(v.name, kind, null) : null
}

/**
 * The aliases `instance` declares: its own `aliases:`, then the values of the properties its
 * class names in `aliasProperties`. An entry that cannot be read is left out. Two equal
 * entries are both kept, and so is one equal to the label.
 */
export function readAliases(instance: CorpusInstance, aliasProperties: string[]): Alias[] {
  const out: Alias[] = []
  const aliases = instance.extra['aliases']
  if (Array.isArray(aliases)) {
    for (const v of aliases) {
      const a = entry(v)
      if (a) out.push(a)
    }
  }
  const properties = instance.properties ?? {}
  for (const property of aliasProperties) {
    const value = Object.prototype.hasOwnProperty.call(properties, property)
      ? properties[property]
      : undefined
    const values = Array.isArray(value) ? value : [value]
    for (const v of values) {
      if (typeof v !== 'string') continue
      const a = named(v, null, property)
      if (a) out.push(a)
    }
  }
  return out
}
