/**
 * The corpus node, as it is written on disk.
 *
 * This module used to hold a Markdown parser — `parseNode`, `extractClaims`, `extractLinks`
 * — that three SDKs agreed about exactly and no product ever called. See the Rust
 * reference's `corpus.rs` for the full argument; the short version is that a node is a YAML
 * document, RFC-0002 said so, RFC-0013 closed the question, and neither function the close
 * specified was written.
 *
 * Unknown top-level keys are KEPT, in `extra`. Closing the shape rejected 117 nodes of 117
 * in one derived repository; dropping them silently is worse, and is what a struct that
 * names only the declared keys does.
 */
import YAML from 'yaml'

/** One relationship, as the instance wrote it. */
export interface CorpusLink {
  target: string | null
  relationship: string | null
  /** A standing, or a list of them. Carried here; graded by `edge-untagged` (#587). */
  claim_tag: unknown | null
  source: string | null
}

/** One claim resting on a node in an installed dependency (RFC-0019). */
export interface ExternalCitation {
  package: string | null
  node: string | null
  commit: string | null
  tag: string | null
  span: string | null
}

/**
 * One refusal a node declares in its own prose (RFC-0045).
 *
 * `span` quotes the sentence verbatim, for the reason a citation quotes one; `inference` says in a
 * few words what it declines to conclude, and no check reads it. A field rather than a fourth tag:
 * a refusal is not a standing, and the sentence usually carries a tag of its own.
 */
export interface Refusal {
  span: string | null
  inference: string | null
}

/**
 * A paragraph of the node's prose a person ruled is not a refusal (RFC-0057). The other direction
 * of a ruling: `span` quotes the prose as a `Refusal`'s does. Its own list rather than a flag on
 * `Refusal`, because a `refuses:` entry is one an artifact must answer and this is the opposite.
 */
export interface NotRefusal {
  span: string | null
}

/**
 * A relationship the node's class authors that this node leaves unwritten on purpose (#2052).
 * `span` quotes the sentence of the node's own prose that says why the edge is not there;
 * `only-instance-of` honours an entry only while its span is in the prose.
 */
export interface Withheld {
  relationship: string | null
  span: string | null
}

/** A corpus node: `.yidam/corpus/<class>/<name>.yml`. */
export interface CorpusInstance {
  class: string | null
  label: string | null
  description: string | null
  properties: Record<string, unknown> | null
  links: CorpusLink[] | null
  cites: ExternalCitation[] | null
  /**
   * References to things that are not nodes: an issue, a crate, a catalog entry, a decision.
   * Each entry is a reference in RFC-0032's grammar, as a string — `parseReference` is the reader,
   * and a struct here would be a second encoding of the identifier the grammar already spells.
   *
   * Named rather than left to `extra`'s passthrough, because a destination that is not named is a
   * convention, and a convention is how `[unentered]` happened. Measured before it was added
   * (#783): 496 references across five corpora currently sit inside evidence-tag brackets where
   * nothing can read them.
   */
  references: string[] | null
  /**
   * The refusals this node's prose makes, each quoted verbatim (RFC-0045). Named for
   * `references`' reason: a field that is named is one a check can read.
   */
  refuses: Refusal[] | null
  /** The paragraphs a person ruled are not refusals, each quoted verbatim (RFC-0057). */
  not_refusals: NotRefusal[] | null
  /**
   * The relationships its class authors that this node leaves unwritten, each with the span of
   * its own prose that says why (#2052).
   */
  withholds: Withheld[] | null
  /** Every other top-level key, kept rather than dropped. */
  extra: Record<string, unknown>
}

const DECLARED = new Set([
  'class', 'label', 'description', 'properties', 'links', 'cites', 'references', 'refuses',
  'not_refusals', 'withholds',
])

function str(v: unknown): string | null {
  return typeof v === 'string' ? v : null
}

function isRecord(v: unknown): v is Record<string, unknown> {
  return typeof v === 'object' && v !== null && !Array.isArray(v)
}

export function emptyInstance(): CorpusInstance {
  return {
    class: null,
    label: null,
    description: null,
    properties: null,
    links: null,
    cites: null,
    references: null,
    refuses: null,
    not_refusals: null,
    withholds: null,
    extra: {},
  }
}

/**
 * Parse one corpus node.
 *
 * No `path` argument: see the Rust reference. Unparseable is the empty instance rather than
 * a throw — one bad file must not take a corpus down.
 *
 * `version: '1.2'` is passed explicitly and is part of the contract rather than a default
 * worth inheriting. YAML 1.1 reads `no` as false and `010` as 8; 1.2 reads both as what they
 * look like. The Python SDK implements 1.1 and is corrected toward this reading for
 * timestamps, which is the case a corpus actually hits.
 */
export function parseInstance(text: string): CorpusInstance {
  let doc: unknown
  try {
    doc = YAML.parse(text, { version: '1.2' })
  } catch {
    return emptyInstance()
  }
  if (!isRecord(doc)) return emptyInstance()

  const links = Array.isArray(doc.links)
    ? doc.links.map((l): CorpusLink => {
        const m = isRecord(l) ? l : {}
        return {
          target: str(m.target),
          relationship: str(m.relationship),
          claim_tag: m.claim_tag === undefined ? null : m.claim_tag,
          source: str(m.source),
        }
      })
    : null

  const cites = Array.isArray(doc.cites)
    ? doc.cites.map((c): ExternalCitation => {
        const m = isRecord(c) ? c : {}
        return {
          package: str(m.package),
          node: str(m.node),
          commit: str(m.commit),
          tag: str(m.tag),
          span: str(m.span),
        }
      })
    : null

  // Every entry is kept as written, including one that is not a string: the reader is
  // `parseReference`, and a lint check is what reports an entry it cannot read. Dropping a
  // malformed entry here would hide it from the check that exists to name it.
  const references = Array.isArray(doc.references)
    ? doc.references.map(r => (typeof r === 'string' ? r : String(r)))
    : null

  const refuses = Array.isArray(doc.refuses)
    ? doc.refuses.map((r): Refusal => {
        const m = isRecord(r) ? r : {}
        return { span: str(m.span), inference: str(m.inference) }
      })
    : null

  const not_refusals = Array.isArray(doc.not_refusals)
    ? doc.not_refusals.map((r): NotRefusal => ({ span: str(isRecord(r) ? r.span : undefined) }))
    : null

  const withholds = Array.isArray(doc.withholds)
    ? doc.withholds.map(
        (w): Withheld => ({
          relationship: str(isRecord(w) ? w.relationship : undefined),
          span: str(isRecord(w) ? w.span : undefined),
        }),
      )
    : null

  const extra: Record<string, unknown> = {}
  for (const [k, v] of Object.entries(doc)) {
    if (!DECLARED.has(k)) extra[k] = v
  }

  return {
    class: str(doc.class),
    label: str(doc.label),
    description: str(doc.description),
    properties: isRecord(doc.properties) ? doc.properties : null,
    links,
    references,
    refuses,
    not_refusals,
    withholds,
    cites,
    extra,
  }
}

/**
 * This node as one JSON-shaped object, which is the cross-language form of the contract.
 *
 * `extra` is nested here and flattened on disk, deliberately: flattening is how the keys are
 * read, and nesting is how they are compared. A fixture that could not tell a declared key
 * from a coined one would pass while the split it exists to check was broken.
 */
export function instanceToJson(i: CorpusInstance): Record<string, unknown> {
  return {
    class: i.class,
    label: i.label,
    description: i.description,
    properties: i.properties,
    links: i.links,
    references: i.references,
    refuses: i.refuses,
    not_refusals: i.not_refusals,
    withholds: i.withholds,
    cites: i.cites,
    extra: i.extra,
  }
}
