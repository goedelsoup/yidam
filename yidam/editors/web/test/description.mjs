import assert from 'node:assert/strict'
import test from 'node:test'
import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { NodeDescription } from '../src/lib/NodeDescription.ts'

function render(source) {
  return renderToStaticMarkup(createElement(NodeDescription, { source }))
}

test('node prose keeps paragraphs and nested emphasis across soft wraps', () => {
  assert.equal(
    render('**Base\nflow _estimate_**\n\n[inference] *Likely* at gauge_id.'),
    '<div class="node-description"><p><strong>Base\nflow <em>estimate</em></strong></p><p>[inference] <em>Likely</em> at gauge_id.</p></div>',
  )
})

test('escaped markers and code stay literal, and descriptions cannot embed HTML or links', () => {
  assert.equal(
    render('Δ \\*literal\\* `**code**` [site](https://example.org) ![img](x) <img src=x>'),
    '<div class="node-description"><p>Δ *literal* <code>**code**</code> [site](https://example.org) ![img](x) &lt;img src=x&gt;</p></div>',
  )
})

test('explicit Markdown line breaks survive within a paragraph', () => {
  assert.equal(
    render('First  \nSecond\\\nThird'),
    '<div class="node-description"><p>First<br/>Second<br/>Third</p></div>',
  )
})
