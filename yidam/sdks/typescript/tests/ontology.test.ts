/**
 * `sourceClasses` — the derivation `orphan-in` exempts on.
 *
 * Held here rather than as a parity fixture: it is not on the parity function list, so
 * `parity-check` neither requires nor runs one. That is a gap worth closing — three
 * transcriptions of one subtle rule pinned only by themselves is the failure the parity
 * loop exists to prevent, one function over — but promoting it is a parity-surface change
 * and belongs in its own PR.
 */
import { describe, expect, it } from 'vitest'

import { isAcyclicGroup, parseClass, sourceClasses, type OntologyClass } from '../src/ontology.ts'

function cls(name: string, edges: [string, string][]): OntologyClass {
  return {
    name,
    label: '',
    description: '',
    properties: [],
    edges: edges.map(([target, direction]) => ({
      relationship: 'r',
      target,
      direction,
      description: '',
      cardinality: '',
      acyclic: false,
      acyclic_group: '',
    })),
    metrics: [],
  }
}

describe('sourceClasses', () => {
  it('does not exempt a class another class points at', () => {
    const sources = sourceClasses([cls('gage', [['concept', 'out']]), cls('concept', [['concept', 'out']])])
    expect(sources.has('concept')).toBe(false)
    expect(sources.has('gage')).toBe(true)
  })

  it('does not treat a self-edge as being pointed at', () => {
    expect(sourceClasses([cls('reach', [['reach', 'out']])])).toEqual(new Set(['reach']))
  })

  it('does not exempt a class that declared no edges', () => {
    expect(sourceClasses([cls('quiet', [])])).toEqual(new Set())
  })

  it('exempts neither end of a directionless declaration', () => {
    expect(sourceClasses([cls('a', [['b', '']]), cls('b', [['c', 'out']])])).toEqual(new Set())
  })
})

/**
 * `metrics:` (RFC-0071) and an edge's `cardinality:` (RFC-0072), read leniently and as
 * written. The compiled schema is pinned by the parity fixtures; these pin the read itself.
 */
describe('parseClass metrics and cardinality', () => {
  it('reads a metric as written, without judging it', () => {
    const cls = parseClass(
      'transfer',
      [
        'metrics:',
        '  - name: total_amount',
        '    aggregate: sum',
        '    over: amount',
        '    by: currency',
        '    description: One total per currency.',
        '  - name: tally',
        '    aggregate: median',
        '    over: nowhere',
        '',
      ].join('\n'),
    )
    expect(cls.metrics).toEqual([
      { name: 'total_amount', aggregate: 'sum', over: 'amount', by: 'currency', description: 'One total per currency.' },
      { name: 'tally', aggregate: 'median', over: 'nowhere', by: '', description: '' },
    ])
  })

  it('costs a malformed metric only itself', () => {
    const cls = parseClass(
      'transfer',
      [
        'properties:',
        '  - name: amount',
        '    type: number',
        'edges:',
        '  - relationship: from',
        '    target: account',
        'metrics:',
        '  - contributions',
        '  - aggregate: count',
        '  - name: 7',
        '  - name: ""',
        '  - name: n',
        '    aggregate: [count]',
        '    over: {a: b}',
        '',
      ].join('\n'),
    )
    expect(cls.properties).toHaveLength(1)
    expect(cls.edges).toHaveLength(1)
    expect(cls.metrics).toEqual([{ name: 'n', aggregate: '', over: '', by: '', description: '' }])
    for (const content of ['metrics: count\n', 'metrics: {name: n}\n', 'metrics: ~\n']) {
      expect(parseClass('transfer', content).metrics).toEqual([])
    }
  })

  it('reads a cardinality as a string or not at all', () => {
    const cls = parseClass(
      'parameter',
      [
        'edges:',
        '  - relationship: parameter-of',
        '    target: model',
        '    cardinality: one',
        '  - relationship: cites',
        '    target: source',
        '    cardinality: [one, many]',
        '  - relationship: notes',
        '    target: memo',
        '',
      ].join('\n'),
    )
    expect(cls.edges.map((e) => e.cardinality)).toEqual(['one', '', ''])
  })

  it('reads an edge as acyclic only when it says true', () => {
    const cls = parseClass(
      'unit',
      [
        'edges:',
        '  - relationship: requires',
        '    target: unit',
        '    acyclic: true',
        '  - relationship: part-of',
        '    target: course',
        '    acyclic: false',
        '  - relationship: amends',
        '    target: unit',
        "    acyclic: 'true'",
        '  - relationship: notes',
        '    target: memo',
        '',
      ].join('\n'),
    )
    expect(cls.edges.map((e) => e.acyclic)).toEqual([true, false, false, false])
  })

  it('reads a slug as an acyclic group, and no other string (#2382)', () => {
    const cls = parseClass(
      'unit',
      [
        'edges:',
        '  - relationship: requires',
        '    target: unit',
        '    acyclic: prerequisite',
        '  - relationship: builds-on',
        '    target: unit',
        '    acyclic: true',
        '  - relationship: amends',
        '    target: unit',
        "    acyclic: ''",
        '  - relationship: cites',
        '    target: unit',
        "    acyclic: 'false'",
        '  - relationship: notes',
        '    target: unit',
        '    acyclic: Prerequisite Order',
        '',
      ].join('\n'),
    )
    expect(cls.edges.map((e) => [e.acyclic, e.acyclic_group])).toEqual([
      [true, 'prerequisite'],
      [true, ''],
      [false, ''],
      [false, ''],
      [false, ''],
    ])
    expect(isAcyclicGroup('prerequisite-order')).toBe(true)
    for (const s of ['', 'true', 'false', 'Order', 'an order', '-order']) {
      expect(isAcyclicGroup(s)).toBe(false)
    }
  })

  it('reads no YAML boolean word as an acyclic group (#2382)', () => {
    for (const s of ['y', 'n', 'yes', 'no', 'on', 'off']) {
      expect(isAcyclicGroup(s)).toBe(false)
    }
    const cls = parseClass(
      'unit',
      [
        'edges:',
        '  - relationship: requires',
        '    target: unit',
        '    acyclic: no',
        '  - relationship: amends',
        '    target: unit',
        '    acyclic: off',
        '  - relationship: cites',
        '    target: unit',
        '    acyclic: yes',
        '',
      ].join('\n'),
    )
    expect(cls.edges.map((e) => [e.acyclic, e.acyclic_group])).toEqual([
      [false, ''],
      [false, ''],
      [false, ''],
    ])
  })
})
