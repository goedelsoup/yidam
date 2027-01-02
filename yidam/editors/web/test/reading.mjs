import assert from 'node:assert/strict'
import test from 'node:test'
import { filterNodes } from '../src/lib/filter.ts'
import { statusRows } from '../src/lib/status.ts'

const nodes = [
  { node: 'flow/low.yml', label: 'Low FLOW', class: 'Flow', links: [{ target: 'other' }] },
  { node: 'gauge/a.b.yml', label: 'A.B and a.b', class: 'station' },
  { node: 'axb.yml' },
]

test('filtering keeps the original records and matches each visible field independently', () => {
  const { rows, parts } = filterNodes(nodes, '  FlOw ')
  assert.deepEqual(rows, [nodes[0]])
  assert.equal(rows[0], nodes[0])
  assert.deepEqual(parts(nodes[0].label), ['Low ', 'FLOW', ''])
  assert.deepEqual(parts(nodes[0].node), ['', 'flow', '/low.yml'])
  assert.deepEqual(parts(nodes[0].class), ['', 'Flow', ''])
  assert.deepEqual(filterNodes(nodes, 'station').rows, [nodes[1]])
  assert.deepEqual(filterNodes(nodes, 'other').rows, [])
  assert.deepEqual(filterNodes(nodes, 'yml low').rows, [])
})

test('punctuation is literal, repeats keep their case and clearing restores the table', () => {
  const { rows, parts } = filterNodes(nodes, 'a.b')
  assert.deepEqual(rows, [nodes[1]])
  assert.deepEqual(parts(nodes[1].label), ['', 'A.B', ' and ', 'a.b', ''])
  assert.deepEqual(filterNodes(nodes, '[(').rows, [])
  assert.deepEqual(filterNodes(nodes, '  ').rows, nodes)
  assert.deepEqual(filterNodes(nodes, '').parts('A.B'), ['A.B'])
})

test('the count distinguishes an empty filter result from a cleared filter', () => {
  assert.equal(filterNodes(nodes, 'flow').message, '1 of 3 nodes')
  assert.equal(filterNodes(nodes, 'unmatched'.repeat(100)).message, 'No matches in 3 nodes.')
  assert.equal(filterNodes(nodes, '   ').message, '3 nodes')
  assert.equal(filterNodes(nodes.slice(0, 1), '').message, '1 node')
})

test('standing counts preserve zero, distinguish missing counts and keep unknown report fields', () => {
  const { counts, groups } = statusRows({
    format_version: '1', yidam: {}, claims_verified: 0, claims_open: 7, edge_claims_open: 2, extra: true,
  })
  assert.deepEqual(counts, [
    { standing: 'verified', text: 0, edges: undefined },
    { standing: 'open', text: 7, edges: 2 },
  ])
  assert.deepEqual(groups, [{ title: 'Corpus', rows: [['extra', true]] }])
  assert.deepEqual(statusRows({ nodes: 0 }).counts, [])
})

test('status groups each remaining field once and keeps older reports readable', () => {
  const { counts, groups } = statusRows({
    nodes: 8, active_phases: 2, computed_files: 0, extra: 'new', index_present: false, claims_open: 3,
  })
  assert.deepEqual(counts, [{ standing: 'open', text: 3, edges: undefined }])
  assert.deepEqual(groups, [
    { title: 'Corpus', rows: [['nodes', 8], ['extra', 'new']] },
    { title: 'Work', rows: [['active_phases', 2]] },
    { title: 'Index and calculations', rows: [['computed_files', 0], ['index_present', false]] },
  ])
  assert.deepEqual(statusRows({ claims_open: 0 }).groups, [])
})
