// What the module was asked to do, on reports cut from a real corpus branch:
// three commits (one off-vocabulary), one added and one modified node, a
// broken link that fails graph-check and lint, and a clean regen.

import { expect, test } from 'claude-code/testing'
import type { TestBody } from 'claude-code/testing'

const ROOT = '/corpus'
const BASE = 'f1d67712f529dd66b220298f374bbe1f7ae9861c'

const PANE = {
  plugin: 'yidam',
  component: 'Pane',
  requestId: 'yidam-review',
  props: {
    title: 'yidam review',
    isFocused: false,
    bodyColumns: 80,
    placement: 'dock',
    scroll: { offset: 0, bodyRows: 40 },
    view: {},
  },
} as const

const BAND = {
  plugin: 'yidam',
  component: 'AbovePrompt',
  props: {
    hasSurvey: false,
    isCollapsed: false,
    isWorking: false,
    maxRows: 10,
    bodyColumns: 80,
    scroll: { offset: 0, bodyRows: 10 },
    view: {},
  },
} as const

const RUN = {
  command: 'yidam-review',
  origin: { kind: 'composer' },
  presentation: { isFullscreen: false, columns: 80 },
} as const

const ENVELOPE = { format_version: '1', yidam: { version: '0.27.0', commit: 'd36075c', features: ['reports'] }, root: ROOT }

type Ran = { exitCode: number; stdout: string; stderr: string; isStdoutTruncated: boolean; isStderrTruncated: boolean }

function ran(exitCode: number, stdout: string, stderr = ''): Ran {
  return { exitCode, stdout, stderr, isStdoutTruncated: false, isStderrTruncated: false }
}

function report(body: Record<string, unknown>, exitCode = 0, stderr = ''): Ran {
  return ran(exitCode, JSON.stringify({ ...ENVELOPE, ...body }), stderr)
}

/** One answer per subcommand, as `yidam <subcommand> ... --format json` gave it. */
const REPORTS: Record<string, Ran> = {
  log: report({
    total: 3,
    epistemic: 3,
    operational: 0,
    entries: [
      { short: '5f27ffcf', kind: 'epistemic', verb: '', subject: 'update stuff' },
      { short: 'fd49797d', kind: 'epistemic', verb: 'revise', subject: 'revise: the example observation' },
      { short: 'be178e7e', kind: 'epistemic', verb: 'establish', subject: 'establish: a second concept' },
    ],
  }),
  diff: report({
    nodes: [
      { node: 'corpus/concept/second.yml', status: 'added', label: 'Second concept', claims_changed: 0 },
      { node: 'corpus/observation/example.yml', status: 'modified', label: 'Example observation', claims_changed: 2 },
    ],
    edges: [
      { status: 'added', from: 'Second concept', relationship: 'relates-to', to: '../observation/missing.yml', claims_changed: 0 },
      { status: 'modified', from: 'Example observation', relationship: 'depends-on', to: '../concept/second.yml', claims_changed: 1 },
    ],
  }),
  // A failed gate: exit 1, its report on stdout, and the same verdict as a sentence on stderr.
  'graph-check': report(
    {
      passed: false,
      corpus_empty: false,
      nodes_with_issues: [{ node: '.yidam/corpus/concept/second.yml', issues: ['broken link: ../observation/missing.yml'] }],
      classes_with_issues: [],
    },
    1,
    'Error: graph-check failed: 1 node(s) with issues\n',
  ),
  lint: report(
    {
      gate: { passed: false, new_violations: 1, baselined_violations: 0 },
      checks: [
        { id: 'malformed-yaml', title: 'File that is not the YAML it is read as', severity: 'error', violations: [] },
        {
          id: 'dangling-edge',
          title: 'Edge pointing at nothing',
          severity: 'error',
          violations: [
            { node: '.yidam/corpus/concept/second.yml', detail: 'target does not exist: ../observation/missing.yml', severity: 'error', in_baseline: false },
          ],
        },
        {
          id: 'unrecognized-verb',
          title: 'Commit outside the closed vocabulary',
          severity: 'warn',
          violations: [{ node: '5f27ffcf', detail: 'no `verb: ` prefix — "update stuff"', severity: 'warn', in_baseline: false }],
        },
      ],
    },
    1,
    'Error: lint gate failed: 1 new violation(s)\n',
  ),
  regen: report({ passed: true, stale: [], unclaimed: [] }),
  'check-diff': report({ introduced: 0, aligned: 0, findings: [] }),
  score: report({
    score: {
      source: 'no-kuten',
      rows: [
        { criterion: 'landing', reading: { kind: 'measured', value: 0, shown: '0 of 1 (0%)' }, evidence: ['.yidam/corpus/concept/second.yml — nothing links to this node'] },
      ],
      questions: [],
    },
  }),
  cycle: report({
    owed: [
      { id: 'index', state: 'undeclared' },
      { id: 'catalog', state: 'due' },
    ],
    stale_steps: [],
    in_flight: [],
    blocking: [
      { gate: 'lint', check: 'dangling-edge' },
      { gate: 'graph-check', check: 'graph' },
    ],
    next: [{ act: 'yidam lint', why: '1 finding(s) would fail this gate today' }],
  }),
}

const NOT_A_REPOSITORY = ran(1, '', `Error: not a yidam repository: ${ROOT} has no .yidam/ directory\n`)

/** What the stand-in engine is asked to be for one test. */
type World = {
  /** Whether the session's folder holds `.yidam/`. */
  hasCorpus: boolean
  /** Answers that replace REPORTS' for this test, by subcommand. */
  reports?: Record<string, Ran>
}

/**
 * Stands for the engine beneath the module, and starts the session. Returns
 * every argv the module ran, in order.
 */
async function begin($: Parameters<TestBody>[0], on: Parameters<TestBody>[1], world: World) {
  const argvs: string[][] = []
  const tools: string[] = []
  const fills: string[] = []
  const appended: string[] = []

  // A call on `$` is answered `{ value }`; an event by its own result.
  on('command.register', (_, e) => ({ value: { command: e.name } }))
  on('tool.register', (_, e) => {
    tools.push(e.name)
    return { value: { tool: `mcp__yidam__${e.name}` } }
  })
  on('ui.open', () => ({ value: { isPlaced: true } }))
  on('session.start', (_, e) => ({ cwd: e.cwd }))
  on('fs.exists', (_, e) => ({ value: world.hasCorpus && e.path === `${ROOT}/.yidam` }))
  on('vcs.detect', () => ({ vcs: 'git', root: ROOT, mainRoot: null, revision: 'abc', branch: 'review-demo', defaultBranch: 'main', remote: null }))
  on('vcs.diff', () => ({
    base: BASE,
    files: [{ path: '.yidam/corpus/concept/second.yml', renamedFrom: null, added: 12, removed: 1, isBinary: false, isUntracked: false }],
  }))
  on('prompt.fill', (_, e) => {
    fills.push(e.text)
    return { isFilled: true, text: e.text, cursor: e.text.length }
  })
  on('session.append', (_, e, next) => {
    for (const block of e.message.content) {
      const text = block['text']
      if (typeof text === 'string') appended.push(text)
    }
    return next(e)
  })
  on('process.run', (_, e) => {
    argvs.push([...e.argv])
    if (e.argv[0] === 'git') {
      // `origin/main` names nothing here; `main` does.
      return { value: e.argv[4] === 'main' ? ran(0, `${BASE}\n`) : ran(128, '', 'fatal: Not a valid object name origin/main\n') }
    }
    const name = e.argv[1] ?? ''
    return { value: world.reports?.[name] ?? REPORTS[name] ?? ran(2, '', `error: unrecognized subcommand '${name}'\n`) }
  })

  await $.session.start({ cwd: ROOT, surface: 'desktop', isInteractive: true })
  return { argvs, tools, fills, appended }
}

test('the command opens the pane and every section draws, on every surface', async ($, on) => {
  const seen = await begin($, on, { hasCorpus: true })

  const said = await $.command.run({ ...RUN, args: '' })
  expect(said.text).toBe('yidam review of f1d67712..HEAD: 3 commits, 2 nodes changed, graph-check failed, lint failed, regen passed. The pane holds the rest.')
  expect(said.context?.[0]).toMatch(/^# yidam review/)

  for (const surface of ['terminal', 'desktop', 'vscode', 'mobile'] as const) {
    const ui = await $.ui.mount({ ...PANE, surface })
    const texts = (await ui.findAll({ type: 'Text' })).map(one => one.text)

    expect(texts).toContain('review-demo · f1d67712..HEAD')
    expect(texts).toContain('since this branch left main · working copy vs f1d67712f529dd66b220298f374bbe1f7ae9861c: 1 file +12 -1 · yidam 0.27.0')
    expect(texts).toContain('Commits · 3 (3 epistemic, 0 operational)')
    expect(texts).toContain('  fd49797d revise: the example observation')
    expect(texts).toContain('Knowledge · 2 nodes, 2 edges')
    expect(texts).toContain('  modified corpus/observation/example.yml "Example observation" (2 claims changed)')
    expect(texts).toContain('  added Second concept -relates-to-> ../observation/missing.yml')
    expect(texts).toContain('  modified Example observation -depends-on-> ../concept/second.yml (1 claim changed)')
    expect(texts).toContain('Gates · what CI will say')
    expect(texts).toContain('  regen --check passed')
    expect(texts).toContain('Advisory · questions, never a gate')
    expect(texts).toContain('  alignment · 0 introduced, 0 aligned')
    expect(texts).toContain('      landing: 0 of 1 (0%)')
    expect(await ui.find({ key: 'rerun' })).toBeDefined()
    await ui.unmount()
  }

  // The module wrote nothing: every yidam argv is a read, asked for as JSON.
  const yidam = seen.argvs.filter(argv => argv[0] !== 'git')
  expect(yidam.every(argv => argv.slice(-2).join(' ') === '--format json')).toBe(true)
  expect(yidam.find(argv => argv[1] === 'regen')).toEqual(['yidam', 'regen', '--check', '--format', 'json'])
})

test('a failed gate draws as a verdict with its findings, not as an error', async ($, on) => {
  await begin($, on, { hasCorpus: true })
  await $.command.run({ ...RUN, args: '' })

  const ui = await $.ui.mount({ ...PANE, surface: 'terminal' })
  const graph = await ui.find({ type: 'Text', text: /graph-check failed/ })
  expect(graph?.props['color']).toBe('error')
  expect(await ui.find({ type: 'Text', text: /second\.yml: broken link: \.\.\/observation\/missing\.yml/ })).toBeDefined()

  // The gate line carries the gate's own counts; the finding carries its own severity.
  const lint = await ui.find({ type: 'Text', text: /lint failed · 1 introduced, 0 baselined/ })
  expect(lint?.props['color']).toBe('error')
  expect(await ui.find({ type: 'Text', text: /error dangling-edge .*target does not exist/ })).toBeDefined()

  // The off-vocabulary commit is flagged where it is listed, in the CLI's words.
  const subject = await ui.find({ type: 'Text', text: /5f27ffcf update stuff/ })
  expect(subject?.props['color']).toBe('warning')
  expect(await ui.find({ type: 'Text', text: /off-vocabulary: no `verb: ` prefix/ })).toBeDefined()

  // Neither stderr sentence is drawn: a report was read.
  expect(await ui.find({ type: 'Text', text: /gate failed|not read|declined/ })).toBeUndefined()
  await ui.unmount()
})

test('outside a corpus the git-only sections draw and the rest carry the refusal', async ($, on) => {
  const seen = await begin($, on, {
    hasCorpus: false,
    reports: {
      'graph-check': NOT_A_REPOSITORY,
      lint: NOT_A_REPOSITORY,
      'check-diff': NOT_A_REPOSITORY,
      // `regen --check` answers wherever a REGEN block is: what it found is drawn, and not as a verdict.
      regen: report({ passed: false, stale: [{ file: 'AGENTS.md', generator: 'routes' }], unclaimed: [] }, 1, 'Error: 1 REGEN block(s) stale\n'),
    },
  })
  const said = await $.command.run({ ...RUN, args: '' })
  // A refusal reads as one in the summary too, in the pane's word for it.
  expect(said.text).toBe(
    'yidam review of f1d67712..HEAD: 3 commits, 2 nodes changed, graph-check declined, lint declined, regen 1 stale block (no .yidam/ here). The pane holds the rest.',
  )

  const ui = await $.ui.mount({ ...PANE, surface: 'desktop' })
  const texts = (await ui.findAll({ type: 'Text' })).map(one => one.text)
  expect(texts).toContain('no .yidam/ here: only the reports that read plain git history answer')
  expect(texts).toContain('Commits · 3 (3 epistemic, 0 operational)')
  expect(texts).toContain('Knowledge · 2 nodes, 2 edges')
  expect(texts.filter(text => text === `  yidam declined: not a yidam repository: ${ROOT} has no .yidam/ directory`)).toHaveLength(3)
  expect(texts).toContain("Gates · a corpus's CI runs these; this folder is not one")
  expect(texts).not.toContain('Gates · what CI will say')
  // No CI here holds that verdict, so the row does not carry its word.
  expect(texts).toContain('  regen --check · 1 stale block, 0 unclaimed · nothing here gates on it')
  expect(texts).not.toContain('  regen --check failed')
  expect(texts).toContain('      stale AGENTS.md (routes)')
  await ui.unmount()

  // No tool for Claude and no loop band where there is no corpus to read.
  expect(seen.tools).toEqual([])
  expect(seen.argvs.some(argv => argv[1] === 'cycle')).toBe(false)
})

test('a binary out of step with the module says so, section by section', async ($, on) => {
  await begin($, on, {
    hasCorpus: true,
    reports: {
      log: ran(0, JSON.stringify({ ...ENVELOPE, format_version: '2', total: 0, epistemic: 0, operational: 0, entries: [] })),
      score: ran(2, '', "error: unexpected argument '--format' found\n\nUsage: yidam score [RANGE]\n"),
      'check-diff': ran(2, '', "error: unrecognized subcommand 'check-diff'\n"),
      regen: ran(2, '', "error: unexpected argument '--format' found\n\nUsage: yidam regen [OPTIONS]\n"),
    },
  })
  const said = await $.command.run({ ...RUN, args: '' })
  // A report that could not be read is not a refusal: the summary keeps the two words apart.
  expect(said.text).toMatch(/graph-check failed, lint failed, regen not read\. The pane/)

  const ui = await $.ui.mount({ ...PANE, surface: 'desktop' })
  const texts = (await ui.findAll({ type: 'Text' })).map(one => one.text)
  expect(texts).toContain('  not read: `yidam log` answered report format 2; this plugin reads format 1, so the plugin and the binary (yidam) are out of step')
  expect(texts).toContain('  not read: this yidam predates `score --format json`; update the binary (yidam)')
  expect(texts).toContain('  not read: this yidam has no `check-diff` command; update the binary (yidam)')
  // One stale report takes no other with it.
  expect(texts).toContain('Knowledge · 2 nodes, 2 edges')
  await ui.unmount()
})

test('a named range reaches every ranged report; with none, the merge base does', async ($, on) => {
  const seen = await begin($, on, { hasCorpus: true })
  const ranged = (argvs: string[][]) => argvs.filter(argv => ['log', 'diff', 'lint', 'check-diff', 'score'].includes(argv[1] ?? ''))

  await $.command.run({ ...RUN, args: 'v1..v2' })
  expect(seen.argvs.some(argv => argv[0] === 'git')).toBe(false)
  expect(ranged(seen.argvs)).toHaveLength(5)
  expect(ranged(seen.argvs).every(argv => argv.includes('v1..v2'))).toBe(true)
  expect(seen.argvs.find(argv => argv[1] === 'lint')).toEqual(['yidam', 'lint', '--commits', '--range', 'v1..v2', '--format', 'json'])

  seen.argvs.length = 0
  await $.command.run({ ...RUN, args: '' })
  expect(seen.argvs.filter(argv => argv[0] === 'git').map(argv => argv[4])).toEqual(['origin/main', 'main'])
  expect(ranged(seen.argvs).every(argv => argv.includes(`${BASE}..HEAD`))).toBe(true)

  // A range that would be read as a flag is never handed to the CLI.
  seen.argvs.length = 0
  const said = await $.command.run({ ...RUN, args: '--record' })
  expect(ranged(seen.argvs).filter(argv => argv[1] !== 'check-diff')).toEqual([])
  expect(seen.argvs.some(argv => argv.includes('--record'))).toBe(false)
  expect(said.text).toMatch(/no range/)
})

test('the tool hands Claude the review the pane then shows', async ($, on) => {
  const seen = await begin($, on, { hasCorpus: true })
  expect(seen.tools).toEqual(['review_range'])

  const answer = await $.tool.call({ tool: 'mcp__yidam__review_range', range: 'main..HEAD' })
  expect(answer.result).toMatchObject({ root: ROOT, range: 'main..HEAD', hasCorpus: true, graph: { kind: 'report', exitCode: 1, data: { passed: false } } })

  const ui = await $.ui.mount({ ...PANE, surface: 'desktop' })
  expect(await ui.find({ type: 'Text', text: /review-demo · main\.\.HEAD/ })).toBeDefined()

  // Handing the review over fills the box and submits nothing.
  await ui.press({ key: 'hand' })
  expect(seen.appended[0]).toMatch(/^# yidam review/)
  expect(seen.fills[0]).toMatch(/^Review this branch from the yidam review above/)
  await ui.press({ key: 'draft' })
  expect(seen.fills[1]).toMatch(/^Draft the pull request description/)

  // Re-run asks for the range last asked for.
  seen.argvs.length = 0
  await ui.press({ key: 'rerun' })
  expect(seen.argvs.find(argv => argv[1] === 'diff')).toEqual(['yidam', 'diff', 'main..HEAD', '--format', 'json'])
  await ui.unmount()
})

test('the loop band draws from cycle, and hides on its button', async ($, on) => {
  // Stands for the engine where the module leaves the band alone.
  on('ui.render', ($, e) => {
    const { Text } = $.ui.resolve(e)

    return <Text>engine</Text>
  })
  const seen = await begin($, on, { hasCorpus: true })
  await $.command.run({ ...RUN, args: '' })
  expect(seen.argvs.find(argv => argv[1] === 'cycle')).toEqual(['yidam', 'cycle', '--format', 'json'])

  for (const surface of ['terminal', 'desktop', 'vscode', 'mobile'] as const) {
    const ui = await $.ui.mount({ ...BAND, surface })
    // Seven clocks may be owed; only the one the report marks `due` is counted.
    const line = await ui.find({ type: 'Text', text: /yidam loop/ })
    expect(line?.text).toBe('yidam loop · 2 blocking · 1 due · 0 in flight · next: yidam lint (1 finding(s) would fail this gate today)')
    await ui.unmount()
  }

  const ui = await $.ui.mount({ ...BAND, surface: 'terminal' })
  await ui.press({ key: 'hide' })
  await ui.unmount()

  const after = await $.ui.mount({ ...BAND, surface: 'terminal' })
  expect(await after.find({ type: 'Text', text: /yidam loop/ })).toBeUndefined()
  expect((await after.find({ type: 'Text' }))?.text).toBe('engine')
  await after.unmount()
})

test('with no corpus the band is left to the engine', async ($, on) => {
  on('ui.render', ($, e) => {
    const { Text } = $.ui.resolve(e)

    return <Text>engine</Text>
  })
  await begin($, on, { hasCorpus: false })
  await $.command.run({ ...RUN, args: '' })

  const ui = await $.ui.mount({ ...BAND, surface: 'desktop' })
  expect((await ui.find({ type: 'Text' }))?.text).toBe('engine')
  await ui.unmount()
})
