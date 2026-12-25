/**
 * What the draft page keeps about a buffer (`src/lib/verdicts.ts`, #2781).
 *
 * The case that matters is a buffer judged clean whose next text nobody judged: a page that kept
 * that verdict as it was would show a green "Clean." over text no check had read.
 */

import assert from 'node:assert/strict'
import { test } from 'node:test'

import { judged, notJudged, orphaned } from '../src/lib/verdicts.ts'

const A = 'gage/a.yml'
const clean = judged({}, { doc: A, diagnostics: [], seq: 1 })

test('a clean verdict does not stand for a later text nobody judged', () => {
  assert.deepEqual(clean[A], { diagnostics: [], stale: false, unjudged: null })
  const after = notJudged(clean, { doc: A, error: 'why' })
  assert.deepEqual(after[A], { diagnostics: [], stale: true, unjudged: 'why' })
  assert.deepEqual(judged(after, { doc: A, diagnostics: [], seq: 2 }), clean, 'the next verdict replaces it')
})

test('a text nobody judged is not a clean one where there was no earlier verdict', () => {
  assert.deepEqual(notJudged({}, { doc: A, error: 'why' })[A], { diagnostics: null, stale: true, unjudged: 'why' })
})

test('only the buffer that was not judged is marked, and a child that exits marks them all', () => {
  const both = judged(clean, { doc: 'gage/b.yml', diagnostics: [], seq: 2 })
  const after = notJudged(both, { doc: A, error: 'why' })
  assert.equal(after['gage/b.yml'].stale, false)
  assert.ok(Object.values(orphaned(both)).every((v) => v.stale && v.unjudged === null))
})
