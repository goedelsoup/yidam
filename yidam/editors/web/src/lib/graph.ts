/**
 * The corpus graph, as the CLI reported it.
 *
 * Shapes and traversal, and no judgement of any kind. Every verdict on this page was made by
 * the binary before this process saw it: `resolved` is the CLI's own path resolution and
 * `exists` is answered by the same test `dangling_edge` gates on, so a broken edge renders as
 * broken here because `yidam graph` said so. `test/boundary.mjs` is what holds that, and
 * `src/lib/cli.ts` is the only door the report comes through.
 *
 * The field names are off `yidam graph --format json` and off the extension's `reports.ts`,
 * not out of a guess. Three of them were guessed once and all three were wrong — `node` rather
 * than `id` is the one that rendered a column of empty cells against a corpus with eight nodes
 * in it, which is how a guess in this position fails: quietly, and looking like an empty
 * corpus.
 *
 * `referencesTo` is reverse traversal, which the extension's `graph.ts` already carries and
 * argues for: `used-by` covers catalog entries only, and `orphan-in` reports the *absence* of
 * inbound edges without ever naming the present ones — so nothing in this system tells a
 * reader what points at the node they are looking at. It inverts an adjacency list the CLI
 * resolved. It does not resolve one, which is the whole difference between an affordance and
 * a verdict here.
 */

import type { YidamReportEnvelope } from './report-schema.generated.d.ts'

// The shapes are `report.schema.json`'s, by way of `report-schema.generated.d.ts` (#1645):
// each type below names the fields this page reads and takes their types from the generated
// envelope. Every `?` is this page's rather than the schema's: it renders whatever a binary
// sent, including a binary older than the field.

type Row<K extends keyof YidamReportEnvelope> = Extract<
  Exclude<YidamReportEnvelope[K], undefined>,
  readonly unknown[]
>[number]

type SchemaNode = Row<'nodes'>
type SchemaLink = Exclude<SchemaNode['links'], undefined>[number]
// `classes` is shared with `fit`, whose class row is a fit and not a definition: the
// definition is the branch that has a `label`.
type SchemaClass = Extract<Row<'classes'>, { label: string }>
type SchemaProperty = SchemaClass['properties'][number]
type SchemaClassEdge = SchemaClass['edges'][number]

/**
 * `target` is the raw text, as authored — relative to the node's own directory. `resolved` is
 * corpus-relative, resolved by the CLI, and empty when it lands outside the corpus; `exists` is
 * the CLI's answer, not this process's. The schema requires both; they stay optional here for
 * a binary older than them.
 */
export type GraphLink = Pick<SchemaLink, 'target' | 'relationship'> &
  Partial<Pick<SchemaLink, 'resolved' | 'exists'>>

/** Corpus-relative `node` is a node's identity throughout, and it is `node`, not `id`. */
export type GraphNode = Pick<SchemaNode, 'node'> &
  Partial<Pick<SchemaNode, 'class' | 'label' | 'description'>> & {
    links?: GraphLink[]
  }

/**
 * A property a class declares.
 *
 * `required` is the distinction `missing-property` gates on: a property declared `true` fails
 * the gate when an instance omits it, and every other omission is reported and forgiven.
 *
 * It did not reach this surface until the CLI change #606 carried. `OntProperty` serialised
 * `name`, `type` and `description` and stopped, so a first draft of the node page rendered a
 * required/optional column from a report that could not answer it and printed "optional" for
 * every property in the corpus — a fabricated verdict arriving as a table column, which is the
 * same failure as one arriving as a check and harder to see.
 *
 * **Optional here, and `undefined` does not mean optional.** A repository pins the binary that
 * governs it and this client is versioned independently, so a corpus on a binary older than
 * the field is a normal state rather than an exceptional one — and `format_version` does not
 * rise for an additive field, by `report.schema.json`'s own rule. `undefined` means *this
 * binary does not report requiredness*, and the page says that rather than guessing, because
 * guessing is what produced the column that had to be removed.
 */
export type GraphProperty = Pick<SchemaProperty, 'name'> &
  Partial<Pick<SchemaProperty, 'type' | 'description' | 'required'>> & {
    /**
     * What `missing-property` does when an instance omits this property (#1155).
     *
     * `required` folds `required: false` and silence into one `false`, and the check treats
     * them differently: silence is reported, and `required: false` is not. A page that
     * labelled every `false` property "reported" was wrong about the ones the class allowed.
     * This is the check's verdict, carried by the binary so the page does not re-derive it.
     * Optional for the reason `required` is: a binary older than the field does not send it.
     */
    omission?: Omission
  }

/** The three verdicts `missing-property` gives an omitted property. */
export type Omission = Exclude<SchemaProperty['omission'], undefined>

/**
 * What omitting a property costs, as far as the binary that answered can say.
 *
 * `omission` when the binary sends it. A binary older than that field still sends `required`,
 * which can tell `gates` from the rest and nothing more, so `false` there is `ungated` rather
 * than `reported`: guessing `reported` is the mistake the field was added to stop. `undefined`
 * means the binary does not report requiredness at all.
 */
export function omissionOf(property: GraphProperty): Omission | 'ungated' | undefined {
  switch (property.omission) {
    case 'gates':
    case 'reported':
    case 'licensed':
      return property.omission
  }
  if (property.required === true) return 'gates'
  if (property.required === false) return 'ungated'
  return undefined
}

/**
 * The words the properties table uses for each answer. It says what happens rather than
 * "required" and "optional", because a reader looking at a node wants to know which omissions
 * fail CI.
 */
export const OMISSION_LABEL: Record<Omission | 'ungated', string> = {
  gates: 'fails the gate',
  reported: 'reported',
  licensed: 'allowed',
  ungated: 'does not gate',
}

/**
 * Whether the binary that answered reports requiredness at all.
 *
 * Asked of the whole set rather than per property, because it is a fact about the binary and
 * not about any one declaration: the CLI emits `required` on every property or on none. So the
 * column appears when the answer is available and is replaced by one sentence when it is not,
 * rather than every row carrying its own shrug.
 */
export function reportsRequired(properties: GraphProperty[]): boolean {
  return properties.length > 0 && properties.every((p) => typeof p.required === 'boolean')
}

export type GraphClassEdge = Pick<SchemaClassEdge, 'relationship'> &
  Partial<Pick<SchemaClassEdge, 'target' | 'direction' | 'description'>>

export type GraphClass = Pick<SchemaClass, 'class'> &
  Partial<Pick<SchemaClass, 'label' | 'description'>> & {
    properties?: GraphProperty[]
    edges?: GraphClassEdge[]
  }

export interface GraphReport {
  nodes?: GraphNode[]
  classes?: GraphClass[]
  /**
   * Where the corpus lives, relative to the root — `.yidam/corpus` by default. The only
   * report that says, and the one field the overlay bridge needs to address a buffer that
   * is not a file yet (`overlay.ts`). Optional for the reason `required` is.
   */
  corpus_dir?: YidamReportEnvelope['corpus_dir']
}

/** The node with this identity, or nothing. A miss is a real state — see `[...id].astro`. */
export function nodeById(nodes: GraphNode[], id: string): GraphNode | undefined {
  return nodes.find((n) => n.node === id)
}

/** The class declaration behind a node, for reading its properties beside its values. */
export function classOf(classes: GraphClass[], node: GraphNode): GraphClass | undefined {
  return node.class === undefined ? undefined : classes.find((c) => c.class === node.class)
}

export interface Reference {
  /** The node holding the edge. */
  from: string
  relationship: string
}

/**
 * Every inbound edge to a node, by inverting what the CLI already resolved.
 *
 * Matched on `resolved` rather than on `target`: `target` is relative to the *authoring*
 * node's directory, so two different nodes can carry the same `target` string and mean two
 * different files. Comparing the raw text would be this process doing the path resolution the
 * CLI is here to do — the exact re-derivation the gates exist to stop, arriving as a
 * three-line convenience.
 */
export function referencesTo(nodes: GraphNode[], id: string): Reference[] {
  const out: Reference[] = []
  for (const node of nodes) {
    for (const link of node.links ?? []) {
      if (link.resolved === id) out.push({ from: node.node, relationship: link.relationship })
    }
  }
  return out
}

/**
 * A node's URL.
 *
 * Segment by segment, because a node's identity is a path and `/` is what separates its parts
 * rather than something to escape. `encodeURIComponent` on the whole string would turn
 * `concept/low-flow.yml` into one segment containing `%2F`, which the rest route then reads
 * back as a single name that matches no node.
 */
export function nodeHref(id: string): string {
  return `/node/${id.split('/').map(encodeURIComponent).join('/')}`
}
