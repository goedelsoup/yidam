/**
 * The browse table, filtered in the browser — and RFC-0030's Phase 1 spike, landed.
 *
 * # Why this exists as an island at all
 *
 * #606 asks Phase 1 to find out whether the design system's React components survive client
 * bundling, because nothing had ever hydrated one: `yidam/web/docs/astro.config.mjs:243-246`
 * records that no `client:*` directive appears on any quality page, so React ran at build time
 * and none of it was ever shipped to a reader. Phase 2's forms are specified in terms of these
 * components, so the answer had to arrive before something depended on it.
 *
 * The answer is landed rather than written down. A spike run once in a throwaway tree answers
 * the question for a build nobody runs again; this one is answered by `mise run ci-editor-web`
 * every time, and `test/hydration.mjs` is what reads the answer.
 *
 * `SearchField` still exercises the shared `Input` and its stateful focus ring.
 * The filter appears only once the island can handle input.
 *
 * # Why filtering is an affordance and not a verdict
 *
 * RFC-0016's rule is **TypeScript computes affordances; the CLI computes verdicts**, and this
 * file is on the side of it that got a Node process in the reversal — so the line matters here
 * more than anywhere else in the package.
 *
 * Every row below was resolved by the binary before this component saw it. `exists` is
 * `dangling_edge`'s own answer and the strikethrough renders it; `resolved` is the CLI's path
 * resolution. Substring-matching a list a person is looking at decides nothing about the
 * corpus — it decides what is on their screen, which is the definition of an affordance and
 * is why no gate in `test/boundary.mjs` has anything to say about this file.
 *
 * `.jsx`, and no longer for a reason about the gates. This file was written `.jsx` because
 * `design_tokens.rs`'s consumer scan read `css`, `astro` and `jsx` — a constraint that lived
 * in this comment and was enforced by whoever remembered it. #611 put `ts` and `tsx` in scope
 * there and in the prop scan, so the extension of the next island is free again: every colour
 * here is a `var(--…)` or a class from `app.css`, and that is held wherever it is written.
 */

import React, { useId, useMemo, useState, useSyncExternalStore } from 'react'

import { Button, SearchField, SearchResults } from '../../../../design/index.js'
import { filterNodes } from '../lib/filter.ts'
import { nodeHref } from '../lib/graph.ts'

// The static table needs no controls until React can respond to input.
const subscribe = () => () => {}

export function NodeTable({ nodes }) {
  const ready = useSyncExternalStore(subscribe, () => true, () => false)
  const filterId = useId()
  const [query, setQuery] = useState('')

  const { rows, message, parts } = useMemo(() => filterNodes(nodes, query), [nodes, query])
  function highlight(text) {
    return parts(text).map((part, i) => i % 2 ? <mark className="ds-match" key={i}>{part}</mark> : part)
  }

  function clearFilter() {
    setQuery('')
    document.getElementById(filterId)?.focus()
  }

  return (
    <>
      {ready && (
        <div className="node-filter">
          <SearchField
            id={filterId}
            label="Filter nodes"
            value={query}
            onChange={setQuery}
            placeholder="Path, label or class"
          />
        </div>
      )}
      <SearchResults state={rows.length ? 'ready' : 'empty'} message={message}>
        <table className="corpus nodes" aria-label="Corpus nodes">
          <thead>
            <tr>
              <th scope="col">Node</th>
              <th scope="col">Class</th>
              <th scope="col">Edges</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((node) => (
              <tr key={node.node}>
                <td>
                  <a className="node-link" href={nodeHref(node.node)}>
                    {node.label && <span className="node-title">{highlight(node.label)}</span>}
                    <code>{highlight(node.node)}</code>
                  </a>
                </td>
                <td data-label="Class"><span>{node.class ? highlight(node.class) : '—'}</span></td>
                <td data-label="Edges">
                  {node.links?.length ? (
                    <ul className="edges">
                      {node.links.map((link, index) => (
                        <li
                          key={`${link.relationship}:${link.target}:${index}`}
                          className={link.exists === false ? 'dangling' : undefined}
                        >
                          <span className="relationship">{link.relationship}</span>{' '}
                          <code>{link.resolved || link.target}</code>
                        </li>
                      ))}
                    </ul>
                  ) : (
                    <span className="node-empty">—</span>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </SearchResults>
      {rows.length === 0 && nodes.length > 0 && (
        <div className="node-recovery">
          <Button size="sm" variant="ghost" onClick={clearFilter}>Clear filter</Button>
        </div>
      )}
    </>
  )
}
