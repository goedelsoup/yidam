import type { GraphNode } from './graph.ts'

/** Use one literal pattern to filter and highlight. Odd parts are the original matched text. */
export function filterNodes(nodes: GraphNode[], query: string) {
  const term = query.trim()
  if (!term) return { rows: nodes, parts: (text: string) => [text] }

  const literal = term.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  const pattern = new RegExp(`(${literal})`, 'iu')
  const rows = nodes.filter(({ node, label, class: kind }) =>
    [node, label, kind].some((field) => field && pattern.test(field)),
  )
  return { rows, parts: (text: string) => text.split(pattern) }
}
