/**
 * What the draft page keeps about a buffer (`src/lib/verdicts.ts`, #2781).
 *
 * The case that matters is a buffer judged clean whose next text nobody judged: a page that kept
 * that verdict as it was would show a green "Clean." over text no check had read.
 */

import assert from 'node:assert/strict'
import { test } from 'node:test'

import { judged, notJudged, orphaned, refused } from '../src/lib/verdicts.ts'

const A = 'gage/a.yml'
const clean = judged({}, { doc: A, diagnostics: [], seq: 1 })

test('a clean verdict does not stand for a later text nobody judged', () => {
  assert.deepEqual(clean[A], { diagnostics: [], stale: false, unjudged: null, send: null })
  const after = notJudged(clean, { doc: A, error: 'why' })
  assert.deepEqual(after[A], { diagnostics: [], stale: true, unjudged: 'why', send: null })
  assert.deepEqual(judged(after, { doc: A, diagnostics: [], seq: 2 }), clean, 'the next verdict replaces it')
})

test('a text nobody judged is not a clean one where there was no earlier verdict', () => {
  const after = notJudged({}, { doc: A, error: 'why' })
  assert.deepEqual(after[A], { diagnostics: null, stale: true, unjudged: 'why', send: null })
})

test('only the buffer that was not judged is marked, and a child that exits marks them all', () => {
  const both = judged(clean, { doc: 'gage/b.yml', diagnostics: [], seq: 2 })
  const after = notJudged(both, { doc: A, error: 'why' })
  assert.equal(after['gage/b.yml'].stale, false)
  assert.ok(Object.values(orphaned(both)).every((v) => v.stale && v.unjudged === null))
})

test('a refusal to this page goes with the next verdict, whoever that verdict was for', () => {
  // The stream says it was not judged, and the 503 says it again to the page that sent it.
  const said = refused(notJudged(clean, { doc: A, error: 'why' }), A, 'why')
  assert.deepEqual(said[A], { diagnostics: [], stale: true, unjudged: 'why', send: 'why' })
  assert.deepEqual(judged(said, { doc: A, diagnostics: [], seq: 3 }), clean)
  assert.equal(refused({}, A, 'gone')[A].diagnostics, null, 'a refusal is not a verdict')
})
