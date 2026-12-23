/**
 * Quick fixes: what is offered, where, and that the edit is the one `yidam lint --fix` makes.
 *
 * The pure half is driven with reports written out here. The last test runs a real binary and
 * compares its own `--fix` with the offered edit applied the way an editor applies it.
 */

import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import * as fs from 'node:fs'
import * as os from 'node:os'
import * as path from 'node:path'
import { test } from 'node:test'

import { fromLint, type Finding } from '../src/diagnostics.ts'
import { CLOCK_LAG, columnOf, diskAt, quickFixes, withEdits, type QuickFix } from '../src/quickfix.ts'
import { runReports } from '../src/report-run.ts'
import type { LintReport, ReportedFix } from '../src/reports.ts'
import { spawn, type Spawn } from '../src/runner.ts'
import { capture, contractBinary, SKIP, stageFixture } from './stage.ts'

/** A reported edit, found by the text it replaces: byte offsets, as the CLI counts them. */
function reported(file: string, text: string, line: number, found: string, to: string) {
  const raw = Buffer.from(text.split('\n')[line - 1])
  const byte = raw.indexOf(found)
  assert.ok(byte >= 0, `${JSON.stringify(found)} is not on line ${line}`)
  return {
    path: file,
    range: {
      start: { line, byte },
      end: { line, byte: byte + Buffer.byteLength(found) },
    },
    found,
    replacement: to,
  }
}

function finding(fix: ReturnType<typeof reported>[] | undefined, over: Partial<Finding> = {}) {
  const f: Finding = {
    file: 'a.md',
    line: 1,
    level: 'error',
    code: 'some-check',
    message: 'm',
    rationale: 'r',
    baselined: false,
    source: 'yidam',
    ...over,
  }
  return fix ? { ...f, fix: fix as unknown as ReportedFix } : f
}

type Files = Record<string, string>

const cursor = (line: number, character = 0) => ({
  start: { line },
  end: { line, character },
})
const EVERYWHERE = { start: { line: 0 }, end: { line: 10_000, character: 1 } }

/** The lines an editor shows: any ending removed, and a byte order mark hidden. */
const shown = (text: string) => text.replace(/^\uFEFF/, '').split(/\r\n|\r|\n/)

/** What is offered in `file`, for a lint of `disk` and an editor holding `buffers`. */
async function offered(
  findings: Finding[],
  disk: Files,
  { buffers = disk, asked = EVERYWHERE, file = 'a.md' }: {
    buffers?: Files
    asked?: Parameters<typeof quickFixes>[1]
    file?: string
  } = {},
): Promise<QuickFix[]> {
  const placed = await withEdits(findings, async (f) => disk[f] ?? null)
  return quickFixes(
    placed,
    asked,
    (f) => f === file,
    async (f, line) => (f in buffers ? shown(buffers[f])[line - 1] : undefined),
  )
}

/** `text` after one quick fix, by UTF-16 column, with every byte outside the edits kept. */
function applied(text: string, fix: QuickFix): string {
  const lines = text.split('\n')
  for (const e of [...fix.edits].sort((a, b) => b.start - a.start)) {
    const l = lines[e.line - 1]
    lines[e.line - 1] = l.slice(0, e.start) + e.replacement + l.slice(e.end)
  }
  return lines.join('\n')
}

// ── units ────────────────────────────────────────────────────────────────────

test('a byte offset becomes a UTF-16 column, and one inside a character becomes nothing', () => {
  // é is two bytes and one unit; 𝒜 is four bytes and two units.
  const line = 'é𝒜x'
  assert.deepEqual(
    [0, 1, 2, 3, 4, 5, 6, 7, 8].map((b) => columnOf(line, b)),
    [0, null, 1, null, null, null, 3, 4, null],
  )
  assert.equal(columnOf('', 0), 0)
  assert.equal(columnOf('x', -1), null)
})

test('an edit after characters outside the BMP lands on the text it names', async () => {
  const text = 'one\né𝒜 [𝒜](old/𝒜.md) end\n'
  const fix = finding([reported('a.md', text, 2, 'old/𝒜.md', 'new/𝒜.md')])
  const [got] = await offered([fix], { 'a.md': text })
  assert.equal(applied(text, got), 'one\né𝒜 [𝒜](new/𝒜.md) end\n')
})

test('a CRLF file is offered its fix and keeps its endings', async () => {
  const text = 'one\r\nkey: "24"\r\nthree\r\n'
  const fix = finding([reported('a.md', text, 2, '"24"', '24')])
  const [got] = await offered([fix], { 'a.md': text })
  assert.equal(got.edits[0].was, 'key: "24"')
  assert.equal(applied(text, got), 'one\r\nkey: 24\r\nthree\r\n')
})

test('a byte order mark, which an editor hides, does not move the edit', async () => {
  const text = '\uFEFFkey: "24"\nkey: "25"\n'
  const fixes = [
    finding([reported('a.md', text, 1, '"24"', '24')]),
    finding([reported('a.md', text, 2, '"25"', '25')]),
  ]
  const got = await offered(fixes, { 'a.md': text })
  assert.deepEqual(got.map((g) => [g.edits[0].start, g.edits[0].end]), [[5, 9], [5, 9]])
  // The same character further down is text, and an editor counts it.
  const later = 'x\n\uFEFFkey: "24"\n'
  const [second] = await offered([finding([reported('a.md', later, 2, '"24"', '24')])], {
    'a.md': later,
  })
  assert.deepEqual([second.edits[0].start, second.edits[0].end], [6, 10])
})

test('a lone CR, which only an editor counts as a line ending, is offered nothing', async () => {
  const text = 'x\rkey: 1\nkey: 1\n'
  const fix = finding([reported('a.md', text, 2, '1', '2')])
  assert.deepEqual(await offered([fix], { 'a.md': text }), [])
})

// ── what is said, and where ──────────────────────────────────────────────────

test('the title names the check and every change, in the language server\'s words', async () => {
  const text = '([`target.md:1`](target.md#L1))\n'
  const fix = finding(
    [reported('a.md', text, 1, 'L1', 'L3'), reported('a.md', text, 1, '1', '3')],
    { code: 'slid-line-citation' },
  )
  const got = await offered([fix], { 'a.md': text })
  assert.deepEqual(got.map((g) => g.title), [
    'Fix slid-line-citation: `L1` → `L3`, `1` → `3`',
  ])
  // One action holding both edits.
  assert.equal(applied(text, got[0]), '([`target.md:3`](target.md#L3))\n')
})

test('only the lines asked about are offered', async () => {
  const text = 'a old\nplain\nb old\n'
  const fixes = [1, 3].map((line) =>
    finding([reported('a.md', text, line, 'old', 'new')], { line }),
  )
  const lines = async (from: number, to: number, character: number) =>
    (
      await offered(fixes, { 'a.md': text }, {
        asked: { start: { line: from }, end: { line: to, character } },
      })
    ).map((g) => g.edits[0].line)
  assert.deepEqual(await lines(0, 0, 5), [1])
  assert.deepEqual(await lines(1, 1, 3), [])
  // Two whole lines selected, which ends where the third begins.
  assert.deepEqual(await lines(0, 2, 0), [1])
  assert.deepEqual(await lines(2, 2, 0), [3])
  assert.deepEqual(await lines(0, 2, 1), [1, 3])
})

test('a fix is offered at its diagnostic and at its edit', async () => {
  const text = 'top\nmiddle\nold\n'
  const fix = finding([reported('a.md', text, 3, 'old', 'new')], { line: 1 })
  const at = async (line: number) =>
    (await offered([fix], { 'a.md': text }, { asked: cursor(line) })).length
  assert.deepEqual([await at(0), await at(1), await at(2)], [1, 0, 1])
})

test('another file is offered nothing, unless the edit is in it', async () => {
  const disk = { 'a.md': 'top\n', 'b.md': 'x\nold\n', 'c.md': 'x\nold\n' }
  const fix = finding([reported('b.md', disk['b.md'], 2, 'old', 'new')])
  const count = async (file: string, line: number) =>
    (await offered([fix], disk, { file, asked: cursor(line) })).length
  assert.deepEqual([await count('a.md', 0), await count('b.md', 1)], [1, 1])
  assert.deepEqual([await count('b.md', 0), await count('c.md', 1)], [0, 0])
})

// ── stale text ───────────────────────────────────────────────────────────────

test('an unsaved change to the edited line withdraws the fix, and one elsewhere does not', async () => {
  const text = 'top\nkey: "24" # note\n'
  const fix = finding([reported('a.md', text, 2, '"24"', '24')])
  const held = async (buffer: string) =>
    (await offered([fix], { 'a.md': text }, { buffers: { 'a.md': buffer } })).length
  assert.equal(await held(text), 1)
  assert.equal(await held('typed\nkey: "24" # note\n'), 1)
  assert.equal(await held('top\nkey: 24 # note\n'), 0)
  assert.equal(await held(`above\n${text}`), 0)
  assert.equal(await held('top\n'), 0)
  // The same text at the same columns, on what is another line.
  assert.equal(await held('top\ncat: "24" # note\n'), 0)
})

test('a repair is offered whole or not at all', async () => {
  const disk = { 'a.md': 'one old\n', 'b.md': 'two old\n' }
  const both = [
    reported('a.md', disk['a.md'], 1, 'old', 'new'),
    reported('b.md', disk['b.md'], 1, 'old', 'new'),
  ]
  assert.equal((await offered([finding(both)], disk))[0].edits.length, 2)
  // The second edit's text has gone: in the editor, and on disk.
  const buffers = { ...disk, 'b.md': 'two new\n' }
  assert.deepEqual(await offered([finding(both)], disk, { buffers }), [])
  assert.deepEqual(await offered([finding(both)], { 'a.md': disk['a.md'] }, { buffers: disk }), [])
})

test('an edit given twice is made once, and two that collide are not offered', async () => {
  const text = 'one old\n'
  const edit = reported('a.md', text, 1, 'old', 'new')
  const [got] = await offered([finding([edit, edit])], { 'a.md': text })
  assert.equal(got.title, 'Fix some-check: `old` → `new`')
  const other = reported('a.md', text, 1, 'ol', 'xx')
  assert.deepEqual(await offered([finding([edit, other])], { 'a.md': text }), [])
})

test('a file that does not hold what the report found is offered nothing', async () => {
  const text = 'é𝒜 one\r\nplain\r\n'
  const fix = finding([reported('a.md', text, 1, 'one', 'two')])
  assert.equal((await offered([fix], { 'a.md': text })).length, 1)
  // The file and the buffer agree with each other, and not with the report.
  assert.deepEqual(await offered([fix], { 'a.md': 'é𝒜 own\r\nplain\r\n' }), [])
})

// ── reading what lint read ───────────────────────────────────────────────────

function tmp(): string {
  return fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'yidam-fix-')))
}

test('a file written since the lint began is not taken for what lint read', async () => {
  const root = tmp()
  fs.writeFileSync(path.join(root, 'a.md'), 'text\n')
  // An old mtime, which is what a file moved into place keeps.
  fs.utimesSync(path.join(root, 'a.md'), 1, 1)
  const { ctimeMs } = fs.statSync(path.join(root, 'a.md'))
  assert.equal(await diskAt(root, ctimeMs + CLOCK_LAG + 1)('a.md'), 'text\n')
  // Within a clock tick of the start, which side it fell on cannot be told.
  assert.equal(await diskAt(root, ctimeMs + 10)('a.md'), null)
  assert.equal(await diskAt(root, ctimeMs)('a.md'), null)
})

test('a file that is missing, not UTF-8, or outside the repository is not read', async () => {
  const base = tmp()
  const root = path.join(base, 'repo')
  fs.mkdirSync(root)
  fs.writeFileSync(path.join(base, 'theirs.md'), 'text\n')
  fs.symlinkSync(path.join(base, 'theirs.md'), path.join(root, 'link.md'))
  fs.writeFileSync(path.join(root, 'latin.md'), Buffer.from([0xe9, 0x0a]))
  fs.writeFileSync(path.join(root, '..ours.md'), 'text\n')
  const read = diskAt(root, Infinity)
  for (const file of ['gone.md', 'latin.md', 'link.md', '../theirs.md']) {
    assert.equal(await read(file), null, file)
  }
  assert.equal(await read('..ours.md'), 'text\n')
})

/** Long enough that a file just written is plainly older than a lint started now. */
const settled = () => new Promise((r) => setTimeout(r, CLOCK_LAG * 5))

// ── the report ───────────────────────────────────────────────────────────────

function lintReport(violation: Record<string, unknown>): LintReport {
  return {
    format_version: '1',
    yidam: { version: '0.1.0', commit: 'abc1234', features: ['reports'] },
    root: '/r',
    gate: {
      passed: true,
      new_violations: 0,
      baselined_violations: 0,
      stale_baseline_entries: [],
      expired_baseline_entries: [],
    },
    checks: [
      {
        id: 'some-check',
        title: 'T',
        severity: 'error',
        rationale: 'r',
        violations: [{ node: 'a.md', detail: 'd', in_baseline: false, ...violation }],
      },
    ],
  } as unknown as LintReport
}

test('a binary older than the field offers nothing and fails nothing', async () => {
  const { findings } = fromLint(lintReport({}))
  assert.equal(findings.length, 1)
  assert.deepEqual(await offered(findings, { 'a.md': 'old\n' }), [])
})

test('a finding the baseline lists is offered its repair, as `--fix` repairs it', async () => {
  const text = 'one old\n'
  const { findings } = fromLint(
    lintReport({ in_baseline: true, fix: [reported('a.md', text, 1, 'old', 'new')] }),
  )
  const [got] = await offered(findings, { 'a.md': text })
  assert.equal(got.finding.baselined, true)
})

test('a report run places the edits, and drops them where the file changed under it', async () => {
  const root = tmp()
  const file = path.join(root, 'a.md')
  const text = 'one old\n'
  fs.writeFileSync(file, text)
  await settled()
  const report = JSON.stringify(
    lintReport({ fix: [reported('a.md', text, 1, 'old', 'new')] }),
  )
  const edits = async (meanwhile: () => void) => {
    const run: Spawn = async (_bin, args) => {
      if (args[0] !== 'lint') return { stdout: '', stderr: '', code: 1 }
      meanwhile()
      return { stdout: report, stderr: '', code: 0 }
    }
    const out = await runReports('yidam', root, { showBaselined: true }, run)
    assert.ok(out.ok)
    return out.mapped.findings[0].edits
  }
  assert.equal((await edits(() => {}))?.[0].found, 'old')
  assert.equal(await edits(() => fs.writeFileSync(file, 'two old\n')), undefined)
})

// ── against the binary ───────────────────────────────────────────────────────

const CLASS =
  'class: gauge\nlabel: Gauge\ndescription: A gauge.\noutgoing: optional\n' +
  'properties:\n  - name: drainage\n    type: number\n'
const NODE =
  'class: gauge\nlabel: Café\ndescription: At the riffle.\nproperties:\n  drainage: "24"   # été\n'
const PASSAGE = 'one\n\nthe river keeps its old bed\nthree\n'

test('a quick fix leaves what `yidam lint --fix` leaves', async (t) => {
  const bin = await contractBinary(stageFixture('yidam-fix-'))
  if (!bin) return t.skip(SKIP)
  const quote = 'é𝒜 "the river keeps its old bed"'
  const cases: [check: string, file: string, text: string, edits: number][] = [
    ['property-type', '.yidam/corpus/gauge/riffle.yml', NODE, 1],
    ['property-type', '.yidam/corpus/gauge/riffle.yml', NODE.replaceAll('\n', '\r\n'), 1],
    ['broken-prose-link', '.yidam/notes/a.md', 'é𝒜 [𝒜](yidam/𝒜.md)\r\nnext\r\n', 1],
    ['slid-line-citation', '.yidam/notes/a.md', `${quote} ([\`target.md:1\`](target.md#L1))\n`, 2],
  ]
  for (const [check, file, text, edits] of cases) {
    const root = tmp()
    const put = (rel: string, body: string) => {
      fs.mkdirSync(path.dirname(path.join(root, rel)), { recursive: true })
      fs.writeFileSync(path.join(root, rel), body)
    }
    execFileSync('git', ['init', '-q'], { cwd: root })
    put('.yidam/corpus/gauge.ont.yml', CLASS)
    put('.yidam/notes/target.md', PASSAGE)
    put('yidam/𝒜.md', 'A tool.\n')
    put(file, text)
    await settled()

    const out = await runReports(bin, root, { showBaselined: true }, spawn)
    assert.ok(out.ok)
    const read = async (f: string, line: number) =>
      shown(fs.readFileSync(path.join(root, f), 'utf8'))[line - 1]
    const got = await quickFixes(out.mapped.findings, EVERYWHERE, (f) => f === file, read)
    assert.deepEqual(got.map((g) => g.finding.code), [check])
    assert.equal(got[0].edits.length, edits, check)
    assert.equal(fs.readFileSync(path.join(root, file), 'utf8'), text, 'offering wrote the file')

    capture(bin, ['lint', '--fix'], root)
    const fixed = fs.readFileSync(path.join(root, file), 'utf8')
    assert.notEqual(fixed, text, check)
    assert.equal(applied(text, got[0]), fixed, check)
  }
})
