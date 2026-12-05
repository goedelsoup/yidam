// The yidam plugin's hooks module: a pane and a slash command that read a corpus branch
// from yidam's own reports, a read-only tool that hands Claude the same
// review, and one row above the prompt for the practice loop.
//
// Wiring only. Every child process starts in ./yidam.ts; every report is read
// and arranged in ./review.ts.

import { atom, read, update } from 'claude-code'
import type { Register } from 'claude-code'

import type { LoopState, Review, ReviewState } from '../types'
import { collectLoop, collectReview, reviewMarkdown, reviewRows, summaryLine } from './review'
import type { Row } from './review'
import type { Engine } from './yidam'

// Matchers below spell these names as literals: the engine reads them from the source.
const PANE = 'yidam-review'
const TITLE = 'yidam review'
const COMMAND = 'yidam-review'

/** The most rows the pane draws; the surface scrolls them. */
const MOST_ROWS = 400

const NO_REVIEW: ReviewState = { review: null, asked: null, isRunning: false, note: null }
const NO_LOOP: LoopState = { line: null, isHidden: false }

// Change a tag when its value's fields change: it declines what an earlier
// version stored, which outlives a reload.
const reviewAtom = atom({ plugin: 'yidam', key: 'review' } as const, NO_REVIEW, { shape: 'review-1' })
const loopAtom = atom({ plugin: 'yidam', key: 'loop' } as const, NO_LOOP, { shape: 'loop-1' })

const REVIEW_ASK =
  'Review this branch from the yidam review above. Start with what the corpus would now claim that it did not before, then anything a gate failed on, then the advisory questions worth answering before this merges.'
const DRAFT_ASK =
  'Draft the pull request description for this branch from the yidam review above: epistemic changes first (what the corpus now knows), then operational ones, then what the three gates say. Do not open the pull request.'

function absolute(path: string, cwd: string): string {
  if (path.startsWith('/') || cwd === '') return path
  return cwd.endsWith('/') ? cwd + path : `${cwd}/${path}`
}

/** Reads `[range] [--root DIR]`, as typed after the command's name. */
function parseArgs(args: string, cwd: string): { root: string; range: string | null } {
  const words = args.split(/\s+/).filter(word => word !== '')
  let root: string | null = null
  let range: string | null = null
  for (let at = 0; at < words.length; at += 1) {
    const word = words[at] ?? ''
    if (word === '--root') {
      root = words[at + 1] ?? null
      at += 1
    } else if (word.startsWith('--root=')) {
      root = word.slice('--root='.length)
    } else if (range === null) {
      range = word
    }
  }
  return { root: root === null || root === '' ? cwd : absolute(root, cwd), range }
}

// One `yidam cycle` at a time: a second ask while one runs is dropped.
let isLoopRunning = false

// The engine follows `$` only into functions declared at the top of a file.
async function runReview($: Parameters<typeof update>[0] & Engine, ask: { root: string; range: string | null }): Promise<Review | null> {
  if (ask.root === '') {
    await update($, reviewAtom, state => ({ ...state, isRunning: false, note: 'the session folder is not known yet; pass --root DIR' }))
    return null
  }
  await update($, reviewAtom, state => ({ ...state, isRunning: true, note: null }))
  try {
    const review = await collectReview($, ask)
    await update($, reviewAtom, () => ({ review, asked: ask.range, isRunning: false, note: null }))
    return review
  } catch (error) {
    const why = error instanceof Error ? error.message : 'the review could not be read'
    await update($, reviewAtom, state => ({ ...state, isRunning: false, note: why }))
    return null
  }
}

async function refreshLoop($: Parameters<typeof update>[0] & Engine, root: string): Promise<void> {
  if (root === '' || isLoopRunning) return
  isLoopRunning = true
  try {
    const line = await collectLoop($, root)
    await update($, loopAtom, state => ({ ...state, line }))
  } catch {
    // The band is a convenience: with no report it draws nothing.
  } finally {
    isLoopRunning = false
  }
}

export const register: Register = on => {
  // The session's folder, as `session.start` gave it; a reload runs that hook again.
  let cwd = ''
  on('session.start', async ($, e, next) => {
    cwd = e.cwd
    await $.command.register({
      name: COMMAND,
      description: 'Review this branch of a yidam corpus from its own reports, in a pane',
      argumentHint: '[range] [--root DIR]',
    })

    let hasCorpus = false
    try {
      hasCorpus = await $.fs.exists(absolute('.yidam', cwd))
    } catch {
      // Not a corpus, as far as this session can tell.
    }
    if (hasCorpus) {
      // Offered only where there is a corpus to read: elsewhere the gates refuse.
      await $.tool.register({
        name: 'review_range',
        title: 'yidam review',
        description:
          "Reads a yidam corpus branch from yidam's own reports, in one call: the commits in a range (epistemic or operational), the nodes and edges the range changes, the three gates the repository's CI runs (graph-check, lint, regen --check) and two advisory reports (check-diff, score). Read-only. Every verdict in the result is the CLI's; a refused or unreadable section carries the CLI's own sentence for why.",
        whenToUse: 'Before reviewing a branch or pull request of this corpus, or writing its description.',
        inputSchema: {
          type: 'object',
          properties: {
            range: {
              type: 'string',
              description: 'A git range such as main..HEAD. Left out: the work since this branch left the mainline.',
            },
          },
          additionalProperties: false,
        },
        isReadOnly: true,
        isConcurrencySafe: true,
        isDeferred: false,
      })
      // Not awaited: the first prompt does not wait on `yidam cycle`.
      void refreshLoop($, cwd)
    }

    return next(e)
  })

  on('command.run', { command: 'yidam-review' }, async ($, e) => {
    const ask = parseArgs(e.args, cwd)
    await $.ui.open({ id: PANE, title: TITLE })
    const [review] = await Promise.all([runReview($, ask), refreshLoop($, cwd)])
    if (review === null) {
      const state = await read($, reviewAtom)
      return { text: `yidam review: ${state.note ?? 'nothing was read'}` }
    }
    return { text: summaryLine(review), context: [reviewMarkdown(review)] }
  })

  on('tool.run', { tool: 'mcp__yidam__review_range' }, async ($, e) => {
    const said = e['range']
    const range = typeof said === 'string' && said.trim() !== '' ? said.trim() : null
    const [review] = await Promise.all([runReview($, { root: cwd, range }), refreshLoop($, cwd)])
    if (review === null) {
      const state = await read($, reviewAtom)
      return { deny: `yidam review: ${state.note ?? 'nothing was read'}` }
    }
    return { result: review, content: [{ type: 'text', text: reviewMarkdown(review) }] }
  })

  on('turn.complete', async ($, e, next) => {
    const done = await next(e)
    const loop = await read($, loopAtom)
    // A turn may have committed, linted or regenerated: the loop is read again.
    if (!loop.isHidden && loop.line !== null) void refreshLoop($, cwd)
    return done
  })

  on('ui.render', { component: 'Pane', requestId: 'yidam-review' }, async ($, e) => {
    const { Box, Button, Text } = $.ui.resolve(e)
    const state = await read($, reviewAtom)
    const review = state.review

    const rerun = () => runReview($, { root: review?.root ?? cwd, range: state.asked }).then(() => undefined)
    const hand = async (ask: string) => {
      if (review === null) return
      await $.session.append({ message: { type: 'user', content: [{ type: 'text', text: reviewMarkdown(review) }] } })
      await $.prompt.fill({ text: ask })
    }

    const rows: Row[] = review === null ? [] : reviewRows(review)
    const shown = rows.slice(0, MOST_ROWS)

    return (
      <Box flexDirection="column">
        <Box gap={1}>
          <Button key="rerun" label={review === null ? 'Read' : 'Re-run'} onPress={rerun} />
          {review !== null && <Button key="hand" label="Hand to Claude" onPress={() => hand(REVIEW_ASK)} />}
          {review !== null && <Button key="draft" label="Draft PR body" onPress={() => hand(DRAFT_ASK)} />}
        </Box>
        {state.isRunning && <Text dimColor>reading yidam's reports...</Text>}
        {state.note !== null && <Text color="warning">{state.note}</Text>}
        {review === null && !state.isRunning && state.note === null && (
          <Text dimColor>No review yet. /yidam-review [range] [--root DIR] reads one.</Text>
        )}
        {shown.map(row =>
          row.tone === 'head' ? (
            <Text bold>{row.text}</Text>
          ) : row.tone === 'dim' ? (
            <Text dimColor>{row.text}</Text>
          ) : row.tone === 'good' ? (
            <Text color="success">{row.text}</Text>
          ) : row.tone === 'bad' ? (
            <Text color="error">{row.text}</Text>
          ) : row.tone === 'warn' ? (
            <Text color="warning">{row.text}</Text>
          ) : (
            <Text>{row.text}</Text>
          ),
        )}
        {rows.length > shown.length && <Text dimColor>+{rows.length - shown.length} more rows</Text>}
      </Box>
    )
  })

  on('ui.render', { component: 'AbovePrompt' }, async ($, e, next) => {
    const loop = await read($, loopAtom)
    const line = loop.line
    if (e.props.hasSurvey || loop.isHidden || line === null) {
      return next(e)
    }

    const { Box, Button, Text } = $.ui.resolve(e)
    const parts = [`${line.blocking} blocking`, `${line.due} due`, `${line.inFlight} in flight`]
    if (line.staleSteps > 0) parts.push(`${line.staleSteps} stale`)
    const nextAct = line.next === null ? '' : ` · next: ${line.next.act}${line.next.why === '' ? '' : ` (${line.next.why})`}`

    return (
      <Box gap={1}>
        <Text dimColor wrap="truncate-end">
          yidam loop · {parts.join(' · ')}
          {nextAct}
        </Text>
        <Button key="hide" label="Hide" onPress={() => update($, loopAtom, state => ({ ...state, isHidden: true })).then(() => undefined)} />
      </Box>
    )
  })
}
