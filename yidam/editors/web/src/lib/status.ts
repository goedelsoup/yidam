const workFields = new Set([
  'active_phases', 'settled_phases', 'rewritten_phases', 'positions', 'genesis', 'mode',
])

/** Keep text and edge counts separate. Older binaries can omit either series. */
export function statusRows(report: Record<string, unknown>) {
  const rest = new Map(Object.entries(report))
  rest.delete('format_version')
  rest.delete('yidam')

  function count(key: string) {
    const value = rest.get(key)
    if (typeof value !== 'number') return undefined
    rest.delete(key)
    return value
  }

  const counts = ['verified', 'inference', 'open']
    .map((standing) => ({
      standing,
      text: count(`claims_${standing}`),
      edges: count(`edge_claims_${standing}`),
    }))
    .filter(({ text, edges }) => text !== undefined || edges !== undefined)

  const corpus: [string, unknown][] = []
  const work: [string, unknown][] = []
  const index: [string, unknown][] = []
  for (const entry of rest) {
    const [key] = entry
    if (key === 'index_present' || key.startsWith('computed_')) index.push(entry)
    else if (workFields.has(key)) work.push(entry)
    else corpus.push(entry) // Keep unfamiliar fields visible when the CLI adds to the report.
  }
  const groups = [
    { title: 'Corpus', rows: corpus },
    { title: 'Work', rows: work },
    { title: 'Index and calculations', rows: index },
  ].filter(({ rows }) => rows.length > 0)
  return { counts, groups }
}
