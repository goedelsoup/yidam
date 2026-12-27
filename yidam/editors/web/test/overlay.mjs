/**
 * The overlay bridge, supervised against a scripted server — #607, RFC-0030 Phase 2.
 *
 * The server here is a fake that behaves the way `lsp.rs` is pinned to behave: it answers
 * `initialize` with the capability block, publishes diagnostics for a buffer only when the
 * test's `judge` returns some (or when it returned some last time and now returns none), and
 * answers `$/yidam/barrier` with `null` after those publishes. Every verdict a test reads is
 * one the fake produced; what a real finding means is the binary's and is tested there.
 *
 * What is held here is supervision and addressing: which subscriber gets which verdict, what a
 * buffer's URI is, what happens when the child dies with a change in flight, when it is
 * started again and when the bridge gives up, and that the last page leaving stops the child.
 */

import { strict as assert } from 'node:assert'
import { EventEmitter } from 'node:events'
import { PassThrough } from 'node:stream'
import { test } from 'node:test'
import { Framer, frame } from '../src/lib/lsp.ts'
import { OverlayBridge, docIdError, sseEvent } from '../src/lib/overlay.ts'

const ROOT = '/tmp/corpus'
const CORPUS_DIR = '.yidam/corpus'

/**
 * A scripted `yidam serve --lsp`. `judge(uri, text, texts)` is the test's stand-in for the checks,
 * and `texts` is every buffer the server holds.
 * Returns the spawn function and a window onto every process it started.
 */
function scriptedServer({ judge = () => [], unjudged = () => false, delay = () => 0, capabilities = { experimental: { yidam: { unsavedInstances: true } } } } = {}) {
  const children = []
  const spawn = (_command, args, options) => {
    const child = new EventEmitter()
    child.stdin = new PassThrough()
    child.stdout = new PassThrough()
    child.stderr = new PassThrough()
    child.killed = false
    child.alive = true
    /** Records but does not answer — a wedged server, for the in-flight tests. */
    child.mute = false
    child.args = args
    child.cwd = options.cwd
    child.received = []
    /** While an array, the answers collect here, for `flush` to write as one chunk. */
    child.held = null
    child.flush = () => {
      const chunk = Buffer.concat(child.held)
      child.held = null
      child.stdout.write(chunk)
    }
    const answer = (message) => {
      const bytes = Buffer.from(frame(message))
      if (child.held === null) child.stdout.write(bytes)
      else child.held.push(bytes)
    }
    const texts = new Map()
    const published = new Set()
    const reply = (id, result) => answer({ jsonrpc: '2.0', id, result })
    const publish = (uri, diagnostics) => {
      answer({ jsonrpc: '2.0', method: 'textDocument/publishDiagnostics', params: { uri, diagnostics } })
    }
    const framer = new Framer()
    const handle = (m) => {
      if (!child.alive || child.mute) return
      switch (m.method) {
        case 'initialize':
          reply(m.id, { capabilities })
          break
        case 'textDocument/didOpen':
          texts.set(m.params.textDocument.uri, m.params.textDocument.text)
          break
        case 'textDocument/didChange':
          texts.set(m.params.textDocument.uri, m.params.contentChanges[0].text)
          break
        case 'textDocument/didClose':
          texts.delete(m.params.textDocument.uri)
          break
        case 'shutdown':
          reply(m.id, null)
          break
        case 'exit':
          child.die(0, null)
          break
        default:
          // `unjudged(text)` is a check that panics on that text. The server judges every
          // buffer it holds, so the barrier is refused while any of them is such a text, and
          // the child stays up.
          if (m.id !== undefined && [...texts.values()].some((text) => unjudged(text))) {
            const error = { code: -32603, message: 'the last change was not judged' }
            answer({ jsonrpc: '2.0', id: m.id, error })
          } else if (m.id !== undefined) {
            // The barrier, or anything else unknown: publish what changed, then answer.
            for (const [uri, text] of texts) {
              const diagnostics = judge(uri, text, texts)
              if (diagnostics.length > 0) {
                published.add(uri)
                publish(uri, diagnostics)
              } else if (published.has(uri)) {
                published.delete(uri)
                publish(uri, [])
              }
            }
            reply(m.id, null)
          }
      }
    }
    // One message at a time and in order, as the server reads them. `delay` is how long it takes
    // over each, for a test that needs something to happen while others wait.
    let turn = Promise.resolve()
    child.stdin.on('data', (chunk) => {
      for (const m of framer.feed(chunk)) {
        child.received.push(m)
        if (delay() === 0) handle(m)
        else turn = turn.then(() => sleep(delay())).then(() => handle(m))
      }
    })
    child.die = (code, signal, stderr = '') => {
      if (!child.alive) return
      child.alive = false
      if (stderr) child.stderr.write(stderr)
      setImmediate(() => child.emit('exit', code, signal))
    }
    child.kill = () => {
      child.killed = true
      child.die(null, 'SIGTERM')
      return true
    }
    children.push(child)
    return child
  }
  return { spawn, children, last: () => children[children.length - 1] }
}

const session = async () => ({ root: ROOT, binary: { command: '/bin/yidam', reason: 'test' } })
const graph = async () => ({ ok: true, handshake: { ok: true }, report: { corpus_dir: CORPUS_DIR }, resolvedRoot: ROOT })

function bridgeWith(server, extra = {}) {
  return new OverlayBridge({
    session,
    report: graph,
    spawn: server.spawn,
    onProcessExit: () => {},
    ...extra,
  })
}

/** A subscriber that records its events and can wait for the next one matching. */
function page(bridge) {
  const events = []
  const waiters = []
  const send = (event) => {
    events.push(event)
    const i = waiters.findIndex((w) => w.match(event))
    if (i !== -1) waiters.splice(i, 1)[0].resolve(event)
  }
  const sub = bridge.subscribe(send)
  const next = (match) =>
    new Promise((resolve) => {
      waiters.push({ match, resolve })
    })
  return { ...sub, events, next }
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
const tick = () => new Promise((r) => setImmediate(r))
const settle = async (n = 5) => {
  for (let i = 0; i < n; i += 1) await tick()
}

const DANGLING = [
  {
    range: { start: { line: 5, character: 0 }, end: { line: 5, character: 10 } },
    severity: 1,
    code: 'dangling-edge',
    source: 'yidam',
    message: 'target gone.yml does not exist',
  },
]

test('the first event is a status carrying the client id; the handshake follows', async () => {
  const server = scriptedServer()
  const bridge = bridgeWith(server)
  const p = page(bridge)
  assert.equal(p.events[0].event, 'status')
  assert.equal(p.events[0].data.client, p.client)
  assert.ok(['idle', 'starting'].includes(p.events[0].data.state))

  const ready = await p.next((e) => e.event === 'status' && e.data.state === 'ready')
  assert.equal(ready.data.unsavedInstances, true)
  assert.equal(ready.data.corpusDir, CORPUS_DIR)
  assert.equal(ready.data.starts, 1)
  assert.deepEqual(server.last().args, ['serve', '--lsp', '--root', ROOT])
  assert.equal(server.last().cwd, ROOT)
  const init = server.last().received.find((m) => m.method === 'initialize')
  assert.equal(init.params.rootUri, 'file:///tmp/corpus')
  p.close()
})

test('a server that does not declare unsavedInstances is reported as null, not false', async () => {
  const server = scriptedServer({ capabilities: { textDocumentSync: 1 } })
  const bridge = bridgeWith(server)
  const p = page(bridge)
  const ready = await p.next((e) => e.event === 'status' && e.data.state === 'ready')
  assert.equal(ready.data.unsavedInstances, null)
  p.close()
})

test('a change is refused before anything is spawned when it cannot be addressed', async () => {
  const server = scriptedServer()
  const bridge = bridgeWith(server)
  const stranger = await bridge.change('nobody', 'gage/x.yml', '')
  assert.deepEqual(stranger, {
    ok: false,
    status: 409,
    error: 'subscribe to /api/overlay first; this client id is not open',
  })
  const p = page(bridge)
  const bad = await bridge.change(p.client, 'gage.ont.yml', '')
  assert.equal(bad.status, 400)
  assert.match(bad.error, /class directory/)
  p.close()
})

test('docIdError applies the walker’s predicate, and refuses what a path should not carry', () => {
  assert.equal(docIdError('gage/new.yml'), null)
  assert.equal(docIdError('concept/deep/new.yml'), null)
  assert.match(docIdError('new.yml'), /class directory/)
  assert.match(docIdError('gage/new.yaml'), /\.yml file/)
  assert.match(docIdError('gage/gage.ont.yml'), /class/)
  assert.match(docIdError('gage/../x.yml'), /not a path segment: "\.\."/)
  assert.match(docIdError('/gage/x.yml'), /not a path segment: ""/)
  assert.match(docIdError('gage/.hidden.yml'), /not a path segment/)
  assert.match(docIdError('gage/a b.yml'), /not a path segment/)
})

test('a change opens the buffer at the corpus path, then changes it, and each is judged', async () => {
  const server = scriptedServer({
    judge: (_uri, text) => (text.includes('gone.yml') ? DANGLING : []),
  })
  const bridge = bridgeWith(server)
  const p = page(bridge)
  await p.next((e) => e.event === 'status' && e.data.state === 'ready')

  const first = await bridge.change(p.client, 'gage/new.yml', 'links:\n  - target: gone.yml\n')
  assert.equal(first.ok, true)
  const child = server.last()
  const open = child.received.find((m) => m.method === 'textDocument/didOpen')
  assert.equal(open.params.textDocument.uri, 'file:///tmp/corpus/.yidam/corpus/gage/new.yml')
  assert.equal(open.params.textDocument.languageId, 'yaml')
  const barrier = child.received.find((m) => m.method === '$/yidam/barrier')
  assert.ok(barrier, 'no barrier followed the open')
  assert.ok(child.received.indexOf(barrier) > child.received.indexOf(open))

  const verdict = p.events.find((e) => e.event === 'verdict')
  assert.deepEqual(verdict.data.doc, 'gage/new.yml')
  assert.deepEqual(verdict.data.diagnostics, DANGLING)
  assert.equal(verdict.data.seq, first.seq)

  const second = await bridge.change(p.client, 'gage/new.yml', 'links: []\n')
  assert.equal(second.ok, true)
  const change = child.received.find((m) => m.method === 'textDocument/didChange')
  assert.deepEqual(change.params.contentChanges, [{ text: 'links: []\n' }])
  const clean = p.events.filter((e) => e.event === 'verdict').at(-1)
  assert.deepEqual(clean.data.diagnostics, [])
  assert.ok(clean.data.seq > verdict.data.seq)
  p.close()
})

test('a buffer that was always clean still gets a verdict — the barrier, not the silence', async () => {
  const server = scriptedServer()
  const bridge = bridgeWith(server)
  const p = page(bridge)
  await p.next((e) => e.event === 'status' && e.data.state === 'ready')
  const result = await bridge.change(p.client, 'gage/clean.yml', 'class: gage\n')
  assert.equal(result.ok, true)
  const verdicts = p.events.filter((e) => e.event === 'verdict')
  assert.equal(verdicts.length, 1)
  assert.deepEqual(verdicts[0].data, { doc: 'gage/clean.yml', diagnostics: [], seq: result.seq })
  assert.ok(
    !server.last().received.some((m) => m.method === 'textDocument/publishDiagnostics'),
    'the fake published nothing; the verdict came from the barrier',
  )
  p.close()
})

/** What a page is told about its buffers, in order. */
const said = (p) => p.events.filter((e) => e.event !== 'status').map((e) => [e.event, e.data.doc])

test('a text the server could not judge is a 503 and an unjudged event, never a verdict', async () => {
  const server = scriptedServer({ unjudged: (text) => text === 'bad' })
  const bridge = bridgeWith(server)
  const p = page(bridge)
  const other = page(bridge)
  await p.next((e) => e.event === 'status' && e.data.state === 'ready')
  // Judged clean first, on both pages that hold it: that verdict is what must not stand.
  await bridge.change(other.client, 'gage/a.yml', 'x')
  await bridge.change(p.client, 'gage/a.yml', 'x')
  server.last().stderr.write('thread panicked at lint/mod.rs\n')
  await settle()
  const before = p.events.length
  const refused = await bridge.change(p.client, 'gage/a.yml', 'bad')
  assert.equal(refused.ok, false)
  assert.equal(refused.status, 503)
  assert.match(refused.error, /not judged/)
  assert.match(refused.error, /panicked at lint/, 'the reader has no other way to that stderr')
  const event = { event: 'unjudged', data: { doc: 'gage/a.yml', error: refused.error } }
  assert.deepEqual(p.events.slice(before), [event])
  assert.deepEqual(other.events.at(-1), event)

  assert.equal((await bridge.change(p.client, 'gage/a.yml', 'y')).ok, true)
  assert.equal(p.events.at(-1).event, 'verdict')
  assert.equal(server.children.length, 1, 'the child was kept')
  p.close()
  other.close()
})

test('a first text the server cannot judge does not leave the page starting', async () => {
  const server = scriptedServer({ unjudged: (text) => text === 'bad' })
  const bridge = bridgeWith(server)
  const p = page(bridge)
  // Sent before the handshake is answered, so the start replays it.
  const refused = await bridge.change(p.client, 'gage/a.yml', 'bad')
  assert.equal(refused.status, 503)
  const status = p.events.filter((e) => e.event === 'status').at(-1)
  assert.equal(status.data.state, 'ready')
  assert.equal(status.data.unsavedInstances, true)
  assert.ok(said(p).length > 0 && said(p).every(([event]) => event === 'unjudged'), JSON.stringify(said(p)))
  p.close()
})

test('a restart replays every buffer when one cannot be judged', async () => {
  let panics = false
  const server = scriptedServer({ unjudged: (text) => panics && text === 'bad' })
  const bridge = bridgeWith(server)
  const p = page(bridge)
  await p.next((e) => e.event === 'status' && e.data.state === 'ready')
  await bridge.change(p.client, 'gage/a.yml', 'bad')
  await bridge.change(p.client, 'gage/b.yml', 'x')
  server.last().die(1, null)
  await p.next((e) => e.event === 'status' && e.data.state === 'exited')

  panics = true
  const before = said(p).length
  assert.equal((await bridge.change(p.client, 'gage/c.yml', 'y')).status, 503)
  assert.equal(p.events.filter((e) => e.event === 'status').at(-1).data.state, 'ready')
  assert.deepEqual(said(p).slice(before), [
    ['unjudged', 'gage/a.yml'],
    ['unjudged', 'gage/b.yml'],
    ['unjudged', 'gage/c.yml'],
    ['unjudged', 'gage/c.yml'],
  ])

  // Mending the one that panics judges them all, so each is owed its verdict.
  const mended = said(p).length
  assert.equal((await bridge.change(p.client, 'gage/a.yml', 'good')).ok, true)
  assert.deepEqual(said(p).slice(mended).sort(), [
    ['verdict', 'gage/a.yml'],
    ['verdict', 'gage/b.yml'],
    ['verdict', 'gage/c.yml'],
  ])
  p.close()
})

/** Two pages, a buffer each, both judged clean and then both refused over the first one's text. */
async function twoRefused(options = {}) {
  const server = scriptedServer({ unjudged: (text) => text === 'bad', ...options })
  const bridge = bridgeWith(server)
  const a = page(bridge)
  const b = page(bridge)
  await a.next((e) => e.event === 'status' && e.data.state === 'ready')
  await bridge.change(a.client, 'gage/a.yml', 'x')
  await bridge.change(b.client, 'gage/b.yml', 'x')
  assert.equal((await bridge.change(a.client, 'gage/a.yml', 'bad')).status, 503)
  assert.equal((await bridge.change(b.client, 'gage/b.yml', 'z')).status, 503)
  assert.deepEqual(said(b).at(-1), ['unjudged', 'gage/b.yml'])
  return { server, bridge, a, b }
}

test('mending the buffer that panicked judges the other page’s buffer too', async () => {
  const { bridge, a, b } = await twoRefused({ judge: (_uri, text) => (text === 'z' ? DANGLING : []) })
  const before = said(b).length
  assert.equal((await bridge.change(a.client, 'gage/a.yml', 'good')).ok, true)
  assert.deepEqual(said(b).slice(before), [['verdict', 'gage/b.yml']])
  assert.deepEqual(b.events.at(-1).data.diagnostics, DANGLING)
  assert.deepEqual(said(a).at(-1), ['verdict', 'gage/a.yml'])
  // Owed once: the next change elsewhere says nothing more about it.
  const told = said(b).length
  await bridge.change(a.client, 'gage/a.yml', 'better')
  assert.equal(said(b).length, told)
  a.close()
  b.close()
})

test('closing the buffer that panicked judges the other page’s buffer too', async () => {
  for (const leave of [
    ({ bridge, a }) => bridge.release(a.client, 'gage/a.yml'),
    ({ a }) => a.close(),
  ]) {
    const held = await twoRefused()
    const before = said(held.b).length
    const told = said(held.a).length
    leave(held)
    await held.b.next((e) => e.event === 'verdict')
    assert.deepEqual(said(held.b).slice(before), [['verdict', 'gage/b.yml']])
    assert.equal(said(held.a).length, told, 'a page that let the buffer go was told about one')
    held.a.close()
    held.b.close()
  }
})

test('a close that leaves a panicking text behind sends no verdict', async () => {
  const { server, bridge, a, b } = await twoRefused()
  // `b` panics as well now, so letting `a` go mends nothing.
  await bridge.change(b.client, 'gage/b.yml', 'bad')
  const before = said(b).length
  bridge.release(a.client, 'gage/a.yml')
  await settle()
  assert.equal(server.last().received.at(-1).method, '$/yidam/barrier', 'the close was not asked about')
  assert.equal(said(b).length, before)
  // Still owed, and paid when it is mended.
  await bridge.change(b.client, 'gage/b.yml', 'x')
  assert.deepEqual(said(b).slice(before), [['verdict', 'gage/b.yml']])
  a.close()
  b.close()
})

test('a close sent before the other page’s refusal arrives still judges that page', async () => {
  for (const leave of [
    ({ bridge, a }) => bridge.release(a.client, 'gage/a.yml'),
    ({ a }) => a.close(),
  ]) {
    let slow = 0
    const server = scriptedServer({ unjudged: (text) => text === 'bad', delay: () => slow })
    const bridge = bridgeWith(server)
    const a = page(bridge)
    const b = page(bridge)
    await a.next((e) => e.event === 'status' && e.data.state === 'ready')
    await bridge.change(b.client, 'gage/b.yml', 'x')
    await bridge.change(a.client, 'gage/a.yml', 'bad')
    const before = said(b).length
    slow = 5
    const edit = bridge.change(b.client, 'gage/b.yml', 'z')
    await tick()
    assert.equal(said(b).length, before, 'the refusal arrived before the close')
    leave({ bridge, a })
    assert.equal((await edit).status, 503)
    await sleep(50)
    assert.deepEqual(said(b).slice(before), [
      ['unjudged', 'gage/b.yml'],
      ['verdict', 'gage/b.yml'],
    ])
    a.close()
    b.close()
  }
})

test('a refusal and the answer that mends it, read in one chunk, leave the verdict last', async () => {
  const server = scriptedServer({ unjudged: (text) => text === 'bad' })
  const bridge = bridgeWith(server)
  const a = page(bridge)
  const b = page(bridge)
  await a.next((e) => e.event === 'status' && e.data.state === 'ready')
  await bridge.change(a.client, 'gage/a.yml', 'bad')
  await bridge.change(b.client, 'gage/b.yml', 'x')
  const before = said(b).length
  server.last().held = []
  const edit = bridge.change(b.client, 'gage/b.yml', 'z')
  const mend = bridge.change(a.client, 'gage/a.yml', 'good')
  await settle()
  server.last().flush()
  assert.equal((await edit).status, 503)
  assert.equal((await mend).ok, true)
  assert.deepEqual(said(b).slice(before), [
    ['unjudged', 'gage/b.yml'],
    ['verdict', 'gage/b.yml'],
  ])
  a.close()
  b.close()
})

test('a buffer edited from inside the catch-up is not told the earlier answer', async () => {
  const server = scriptedServer({ unjudged: (text) => text === 'bad' })
  const bridge = bridgeWith(server)
  const a = page(bridge)
  const c = page(bridge)
  const edits = []
  let armed = false
  const b = bridge.subscribe((e) => {
    if (armed && e.event === 'verdict') {
      armed = false
      edits.push(bridge.change(c.client, 'gage/c.yml', 'bad'))
    }
  })
  await a.next((e) => e.event === 'status' && e.data.state === 'ready')
  await bridge.change(a.client, 'gage/a.yml', 'bad')
  await bridge.change(b.client, 'gage/b.yml', 'x')
  await bridge.change(c.client, 'gage/c.yml', 'x')
  const before = said(c).length
  armed = true
  await bridge.change(a.client, 'gage/a.yml', 'good')
  assert.equal(edits.length, 1, 'the catch-up told b nothing')
  assert.equal((await edits[0]).status, 503)
  assert.deepEqual(said(c).slice(before), [['unjudged', 'gage/c.yml']])
  a.close()
  b.close()
  c.close()
})

test('after a restart a buffer once refused is told once, by its own replay', async () => {
  const { server, bridge, a, b } = await twoRefused()
  // `a` is replayed first, and `b` has not been sent to the new child when that is answered.
  await bridge.change(a.client, 'gage/a.yml', 'bad')
  server.last().die(1, null)
  await a.next((e) => e.event === 'status' && e.data.state === 'exited')
  const before = said(b).length
  assert.equal((await bridge.change(a.client, 'gage/a.yml', 'good')).ok, true)
  await settle()
  assert.deepEqual(said(b).slice(before), [['verdict', 'gage/b.yml']])
  a.close()
  b.close()
})

test('an answer and a later refusal for one buffer, read in one chunk, leave it unjudged', async () => {
  const server = scriptedServer({ unjudged: (text) => text === 'bad' })
  const bridge = bridgeWith(server)
  const a = page(bridge)
  const b = page(bridge)
  await a.next((e) => e.event === 'status' && e.data.state === 'ready')
  await bridge.change(a.client, 'gage/a.yml', 'x')
  await bridge.change(b.client, 'gage/a.yml', 'x')
  const before = [said(a).length, said(b).length]
  server.last().held = []
  const good = bridge.change(a.client, 'gage/a.yml', 'y')
  await settle()
  const bad = bridge.change(a.client, 'gage/a.yml', 'bad')
  await settle()
  server.last().flush()
  assert.equal((await good).ok, true)
  assert.equal((await bad).status, 503)
  for (const [i, p] of [a, b].entries()) {
    assert.deepEqual(said(p).slice(before[i]), [
      ['verdict', 'gage/a.yml'],
      ['unjudged', 'gage/a.yml'],
    ])
    p.close()
  }
})

test('the replay’s answer and an edit’s refusal, read in one chunk, leave it unjudged', async () => {
  let slow = 0
  const server = scriptedServer({ unjudged: (text) => text === 'bad', delay: () => slow })
  const bridge = bridgeWith(server)
  const a = page(bridge)
  const c = page(bridge)
  await a.next((e) => e.event === 'status' && e.data.state === 'ready')
  await bridge.change(a.client, 'gage/a.yml', 'x')
  await bridge.change(c.client, 'gage/c.yml', 'x')
  server.last().die(1, null)
  await a.next((e) => e.event === 'status' && e.data.state === 'exited')

  const before = said(a).length
  slow = 5
  const restart = bridge.change(c.client, 'gage/c.yml', 'y')
  while (!server.children[1]?.received.some((m) => m.method === '$/yidam/barrier')) await sleep(1)
  server.last().held = []
  const edit = bridge.change(a.client, 'gage/a.yml', 'bad')
  await sleep(50)
  server.last().flush()
  assert.equal((await edit).status, 503)
  await restart
  assert.deepEqual(said(a).slice(before, before + 2), [
    ['verdict', 'gage/a.yml'],
    ['unjudged', 'gage/a.yml'],
  ])
  assert.equal(said(a).at(-1)[0], 'unjudged', JSON.stringify(said(a)))
  a.close()
  c.close()
})

/**
 * The last page leaves with a change in flight, and a new one edits a buffer of the same name on
 * a new child. Returns that page, and `late` to have the old child answer.
 */
async function oldChildAnswersLate({ old, judge }) {
  const server = scriptedServer({ unjudged: (text) => text === 'bad', judge })
  const bridge = bridgeWith(server)
  const first = page(bridge)
  await first.next((e) => e.event === 'status' && e.data.state === 'ready')
  await bridge.change(first.client, 'gage/a.yml', 'x')
  const child = server.last()
  child.held = []
  const inFlight = bridge.change(first.client, 'gage/a.yml', old)
  await settle()
  first.close()
  const second = page(bridge)
  await second.next((e) => e.event === 'status' && e.data.state === 'ready')
  assert.equal(server.children.length, 2)
  const late = async () => {
    child.flush()
    await inFlight
    await settle()
  }
  return { bridge, second, late }
}

test('an old child’s late answer says nothing about a new page’s buffer', async () => {
  for (const [old, then, event] of [
    ['y', 'bad', 'unjudged'],
    ['bad', 'y', 'verdict'],
    ['y', 'z', 'verdict'],
  ]) {
    const { bridge, second, late } = await oldChildAnswersLate({ old })
    await bridge.change(second.client, 'gage/a.yml', then)
    await late()
    assert.deepEqual(said(second), [[event, 'gage/a.yml']], `old ${old}, then ${then}`)
    second.close()
  }
})

test('an old child’s late findings are not the new child’s', async () => {
  const { bridge, second, late } = await oldChildAnswersLate({
    old: 'y',
    judge: (_uri, text) => (text === 'y' ? DANGLING : []),
  })
  await late()
  await bridge.change(second.client, 'gage/a.yml', 'z')
  assert.deepEqual(second.events.at(-1).data.diagnostics, [])
  second.close()
})

/** Reload the page, have the new one edit, and hold it to the findings on a running child. */
async function reloadAndEdit(server, bridge, first) {
  first.close()
  const second = page(bridge)
  const result = await bridge.change(second.client, 'gage/a.yml', 'findings')
  assert.equal(result.ok, true, result.error)
  // Every verdict, not only the last: the child let go answers for a text whose findings are
  // dropped, which reads as clean until the new child corrects it.
  const verdicts = second.events.filter((e) => e.event === 'verdict')
  assert.ok(verdicts.length > 0)
  for (const e of verdicts) assert.deepEqual(e.data.diagnostics, DANGLING)
  assert.equal(bridge.isRunning, true)
  // The child let go was told nothing on this page's behalf, so the new one is asked to open.
  const told = server.last().received.find((m) => m.method.startsWith('textDocument/'))
  assert.equal(told.method, 'textDocument/didOpen')
  second.close()
}

const findings = (_uri, text) => (text === 'findings' ? DANGLING : [])

test('a reload during the handshake puts the new page on a new child', async () => {
  const server = scriptedServer({ judge: findings, delay: () => 5 })
  const bridge = bridgeWith(server)
  const first = page(bridge)
  while (!server.last()?.received.some((m) => m.method === 'initialize')) await sleep(1)
  await reloadAndEdit(server, bridge, first)
})

test('a reload during a replay puts the new page on a new child', async () => {
  let slow = 0
  const server = scriptedServer({ judge: findings, delay: () => slow })
  const bridge = bridgeWith(server)
  const first = page(bridge)
  await first.next((e) => e.event === 'status' && e.data.state === 'ready')
  await bridge.change(first.client, 'gage/a.yml', 'x')
  server.last().die(1, null)
  await first.next((e) => e.event === 'status' && e.data.state === 'exited')
  slow = 5
  const restart = bridge.change(first.client, 'gage/a.yml', 'y')
  while (!server.children[1]?.received.some((m) => m.method === '$/yidam/barrier')) await sleep(1)
  await reloadAndEdit(server, bridge, first)
  await restart
})

test('findings that arrive after a buffer is released do not outlive the child', async () => {
  const server = scriptedServer({ judge: findings })
  const bridge = bridgeWith(server)
  const first = page(bridge)
  await first.next((e) => e.event === 'status' && e.data.state === 'ready')
  const child = server.last()
  child.held = []
  const inFlight = bridge.change(first.client, 'gage/a.yml', 'findings')
  await settle()
  const early = Buffer.concat(child.held)
  child.held = []
  bridge.release(first.client, 'gage/a.yml')
  await settle()
  child.stdout.write(early)
  await inFlight
  first.close()
  const second = page(bridge)
  await bridge.change(second.client, 'gage/a.yml', 'clean')
  assert.deepEqual(second.events.at(-1).data.diagnostics, [])
  second.close()
})

test('a buffer edited while the answer is in flight is not told the earlier one', async () => {
  let slow = 0
  const { bridge, a, b } = await twoRefused({ delay: () => slow })
  slow = 5
  const before = said(b).length
  bridge.release(a.client, 'gage/a.yml')
  // Sent after the close's barrier, and it panics: that barrier's answer is not about it.
  const edit = await bridge.change(b.client, 'gage/b.yml', 'bad')
  assert.equal(edit.status, 503)
  assert.deepEqual(said(b).slice(before), [['unjudged', 'gage/b.yml']])
  a.close()
  b.close()
})

test('a child that dies before the close is answered owes nothing; the replay judges', async () => {
  const { server, bridge, a, b } = await twoRefused()
  const child = server.last()
  child.mute = true
  const before = said(b).length
  bridge.release(a.client, 'gage/a.yml')
  child.die(1, null)
  await b.next((e) => e.event === 'status' && e.data.state === 'exited')
  assert.equal(said(b).length, before)
  const c = page(bridge)
  await c.next((e) => e.event === 'status' && e.data.state === 'ready')
  if (said(b).length === before) await b.next((e) => e.event === 'verdict')
  assert.equal(server.children.length, 2)
  assert.deepEqual(said(b).slice(before), [['verdict', 'gage/b.yml']])
  a.close()
  b.close()
  c.close()
})

test('a verdict goes to the pages holding the buffer and to no other', async () => {
  const server = scriptedServer({ judge: () => DANGLING })
  const bridge = bridgeWith(server)
  const a = page(bridge)
  const b = page(bridge)
  await a.next((e) => e.event === 'status' && e.data.state === 'ready')
  await bridge.change(a.client, 'gage/a.yml', 'x')
  await settle()
  assert.equal(a.events.filter((e) => e.event === 'verdict').length, 1)
  assert.equal(b.events.filter((e) => e.event === 'verdict').length, 0)
  a.close()
  b.close()
})

/** Two drafts with one text have the same finding, as two nodes with one label do. */
const twins = (_uri, text, texts) => ([...texts.values()].filter((t) => t === text).length > 1 ? DANGLING : [])

/** Two pages, each holding a buffer of its own that the server judged clean. */
async function twoClean() {
  const server = scriptedServer({ judge: twins })
  const bridge = bridgeWith(server)
  const a = page(bridge)
  const b = page(bridge)
  await a.next((e) => e.event === 'status' && e.data.state === 'ready')
  await bridge.change(a.client, 'gage/a.yml', 'one')
  await bridge.change(b.client, 'gage/b.yml', 'two')
  const news = (p) => p.events.filter((e) => e.event !== 'status').map((e) => [e.event, e.data.doc, e.data.diagnostics])
  assert.deepEqual(news(a), [['verdict', 'gage/a.yml', []]])
  assert.deepEqual(news(b), [['verdict', 'gage/b.yml', []]])
  return { bridge, a, b, news }
}

test('a change that alters another page’s findings tells that page, and one that does not is not news', async () => {
  const { bridge, a, b, news } = await twoClean()
  const before = b.events.length

  await bridge.change(a.client, 'gage/a.yml', 'three')
  assert.equal(b.events.length, before, 'b was still clean, and was told so again')

  await bridge.change(a.client, 'gage/a.yml', 'two')
  assert.deepEqual(news(b).slice(1), [['verdict', 'gage/b.yml', DANGLING]])
  // The findings are published again on every change, and they are the ones b already has.
  await bridge.change(a.client, 'gage/a.yml', 'two')
  assert.equal(news(b).length, 2, 'b was told the same findings twice')

  await bridge.change(a.client, 'gage/a.yml', 'four')
  assert.deepEqual(news(b).slice(2), [['verdict', 'gage/b.yml', []]])
  const seqs = b.events.filter((e) => e.event === 'verdict').map((e) => e.data.seq)
  assert.deepEqual(seqs, [...new Set(seqs)].sort((x, y) => x - y), 'a page keeps the highest seq')
  a.close()
  b.close()
})

test('a close that alters another page’s findings tells that page', async () => {
  const { bridge, a, b, news } = await twoClean()
  await bridge.change(a.client, 'gage/a.yml', 'two')
  bridge.release(a.client, 'gage/a.yml')
  await settle()
  assert.deepEqual(news(b).slice(1), [
    ['verdict', 'gage/b.yml', DANGLING],
    ['verdict', 'gage/b.yml', []],
  ])
  a.close()
  b.close()
})

test('a child dying mid-session is said out loud, and the next change starts another', async () => {
  const server = scriptedServer({ judge: () => DANGLING })
  const bridge = bridgeWith(server)
  const p = page(bridge)
  await p.next((e) => e.event === 'status' && e.data.state === 'ready')
  await bridge.change(p.client, 'gage/a.yml', 'x')

  // Dies while a change is in flight: the change is answered 503, the page is told.
  const before = p.events.filter((e) => e.event === 'verdict').at(-1).data.seq
  const first = server.last()
  first.mute = true
  const inFlight = bridge.change(p.client, 'gage/a.yml', 'y')
  await tick()
  first.die(101, null, 'thread panicked at lint/mod.rs\n')
  const result = await inFlight
  assert.equal(result.ok, false)
  assert.equal(result.status, 503)
  assert.match(result.error, /exited 101/)
  assert.match(result.error, /panicked/)
  const exited = p.events.filter((e) => e.event === 'status').at(-1)
  assert.equal(exited.data.state, 'exited')
  assert.match(exited.data.detail, /exited 101/)
  assert.match(exited.data.detail, /panicked/)
  assert.equal(bridge.isRunning, false)

  // The next change starts a fresh child, which is told about every buffer the bridge still
  // holds before the new change is judged.
  const again = await bridge.change(p.client, 'gage/b.yml', 'z')
  assert.equal(again.ok, true)
  assert.equal(server.children.length, 2)
  const second = server.last()
  const opens = second.received.filter((m) => m.method === 'textDocument/didOpen').map((m) => m.params.textDocument)
  assert.deepEqual(
    opens.map((d) => [d.uri.split('/').slice(-2).join('/'), d.text]).sort(),
    [
      ['gage/a.yml', 'y'],
      ['gage/b.yml', 'z'],
    ],
  )
  const ready = p.events.filter((e) => e.event === 'status').at(-1)
  assert.equal(ready.data.state, 'ready')
  assert.equal(ready.data.starts, 2)
  // Both buffers' verdicts are fresh — the replayed one and the new one.
  const docs = p.events.filter((e) => e.event === 'verdict' && e.data.seq > before).map((e) => e.data.doc)
  assert.ok(docs.includes('gage/a.yml') && docs.includes('gage/b.yml'), `verdicts after restart: ${docs}`)
  p.close()
})

test('an edit answered while a restart replays the others is not overwritten by the replay', async () => {
  for (const [first, then, last] of [
    ['good', 'bad', 'unjudged'],
    ['bad', 'good', 'verdict'],
  ]) {
    let slow = 0
    let panics = false
    const server = scriptedServer({ unjudged: (text) => panics && text === 'bad', delay: () => slow })
    const bridge = bridgeWith(server)
    const pages = [page(bridge), page(bridge), page(bridge)]
    const [a, b, c] = pages
    await a.next((e) => e.event === 'status' && e.data.state === 'ready')
    await bridge.change(a.client, 'gage/a.yml', first)
    await bridge.change(b.client, 'gage/b.yml', 'x')
    await bridge.change(c.client, 'gage/c.yml', 'x')
    server.last().die(1, null)
    await a.next((e) => e.event === 'status' && e.data.state === 'exited')

    // Any change restarts the child. The edit to `a` goes in once `b` is being replayed.
    panics = true
    slow = 5
    const restart = bridge.change(c.client, 'gage/c.yml', 'y')
    const replaying = (doc) => server.children[1]?.received.some((m) => m.params?.textDocument?.uri?.endsWith(doc))
    while (!replaying('gage/b.yml')) await sleep(1)
    assert.ok(!replaying('gage/c.yml'), 'the replay was over before the edit')
    const edit = await bridge.change(a.client, 'gage/a.yml', then)
    assert.equal(edit.ok, then === 'good')
    assert.equal((await restart).ok, then === 'good')
    assert.deepEqual(said(a).at(-1), [last, 'gage/a.yml'], `${first}, then ${then}: ${JSON.stringify(said(a))}`)
    assert.equal(a.events.filter((e) => e.event === 'status').at(-1).data.state, 'ready')
    for (const p of pages) p.close()
  }
})

test('three starts in a minute is a binary that cannot run here; the bridge stops trying', async () => {
  let now = 1_000_000
  const server = scriptedServer()
  const bridge = bridgeWith(server, { now: () => now })
  const p = page(bridge)
  await p.next((e) => e.event === 'status' && e.data.state === 'ready')

  for (let i = 0; i < 2; i += 1) {
    server.last().die(1, null, `crash ${i}\n`)
    await p.next((e) => e.event === 'status' && e.data.state === 'exited')
    now += 1000
    const r = await bridge.change(p.client, 'gage/a.yml', 'x')
    assert.equal(r.ok, true, `restart ${i + 1} should have worked`)
  }
  assert.equal(server.children.length, 3)
  server.last().die(1, null, 'crash 2\n')
  await p.next((e) => e.event === 'status' && e.data.state === 'exited')
  now += 1000
  const r = await bridge.change(p.client, 'gage/a.yml', 'x')
  assert.equal(r.ok, false)
  assert.equal(r.status, 503)
  assert.match(r.error, /started 3 times in the last minute/)
  assert.match(r.error, /crash 2/)
  assert.equal(server.children.length, 3, 'a fourth child was spawned')
  const status = p.events.filter((e) => e.event === 'status').at(-1)
  assert.equal(status.data.state, 'unavailable')

  // Outside the window the budget is fresh again.
  now += 61_000
  const later = await bridge.change(p.client, 'gage/a.yml', 'x')
  assert.equal(later.ok, false, 'unavailable is sticky within a process; the page reloads to retry')
  p.close()
})

const states = (p) => p.events.filter((e) => e.event === 'status').map((e) => e.data.state)

test('reloading a page many times in a minute never uses up the restart budget', async () => {
  const server = scriptedServer({ judge: findings })
  const bridge = bridgeWith(server, { now: () => 1_000_000 })
  for (let i = 1; i <= 10; i += 1) {
    const p = page(bridge)
    const result = await bridge.change(p.client, 'gage/a.yml', 'findings')
    assert.equal(result.ok, true, `load ${i}: ${result.error}`)
    assert.deepEqual(p.events.at(-1).data.diagnostics, DANGLING)
    assert.ok(!states(p).includes('unavailable'))
    // The page is still told how many there have been.
    assert.equal(p.events.filter((e) => e.event === 'status').at(-1).data.starts, i)
    p.close()
  }
})

/** `server`, whose children keep their answers for `flush` while `holding()`. No timer to race. */
const heldSpawn = (server, holding = () => true) => (...args) => {
  const child = server.spawn(...args)
  if (holding()) child.held = []
  return child
}

test('reloading during the handshake many times never uses up the restart budget', async () => {
  const server = scriptedServer({ judge: findings })
  let hold = true
  const bridge = bridgeWith(server, { spawn: heldSpawn(server, () => hold), now: () => 1_000_000 })
  for (let i = 1; i <= 10; i += 1) {
    const p = page(bridge)
    await settle()
    assert.equal(server.children.length, i, `load ${i} started no child`)
    assert.equal(states(p).at(-1), 'starting')
    p.close()
    // The old child's handshake answer comes after the page left.
    server.last().flush()
  }
  hold = false
  const last = page(bridge)
  const result = await bridge.change(last.client, 'gage/a.yml', 'findings')
  assert.equal(result.ok, true, result.error)
  last.close()
})

test('a child that dies or is killed after it was let go is not a crash', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  for (const [how, end] of [
    ['dies', (child) => child.die(101, null, 'thread panicked\n')],
    ['is killed after the grace', () => t.mock.timers.tick(2000)],
  ]) {
    const server = scriptedServer()
    const bridge = bridgeWith(server, { now: () => 1_000_000 })
    let p = page(bridge)
    for (let i = 1; i <= 5; i += 1) {
      await settle()
      assert.equal(states(p).at(-1), 'ready', `load ${i}, where each child ${how}`)
      const child = server.last()
      child.mute = true
      p.close()
      // The next page is up when the old child goes, and hears nothing of it.
      p = page(bridge)
      await settle()
      assert.equal(child.alive, true)
      end(child)
      await settle()
      assert.equal(child.alive, false)
      assert.ok(!states(p).includes('exited'))
    }
    assert.equal(bridge.isRunning, true)
    p.close()
  }
})

test('crashes reach the budget on their own count, whatever reloads come between them', async () => {
  let hold = false
  const server = scriptedServer()
  const bridge = bridgeWith(server, { spawn: heldSpawn(server, () => hold), now: () => 1_000_000 })
  let p = page(bridge)
  await settle()
  const reload = async (state = 'ready') => {
    p.close()
    p = page(bridge)
    await settle()
    assert.equal(states(p).at(-1), state, `after ${server.children.length} children`)
  }
  const crash = async (stderr) => {
    // A second page comes and goes. The child was not let go, so its start still counts.
    page(bridge).close()
    server.last().die(1, null, stderr)
    await settle()
    assert.equal(states(p).at(-1), 'exited')
  }

  await reload()
  await reload()
  await crash('crash 1\n')
  // This page leaves with no child to let go, so the crash stays counted.
  await reload()
  await reload()
  await reload()
  // The second is in the handshake.
  hold = true
  await reload('starting')
  await crash('crash 2\n')
  hold = false
  await reload()
  await reload()
  await crash('crash 3\n')

  const spawned = server.children.length
  assert.equal(spawned, 9)
  const refused = await bridge.change(p.client, 'gage/a.yml', 'x')
  assert.equal(refused.status, 503)
  assert.match(refused.error, /started 3 times in the last minute and has not stayed up/)
  assert.match(refused.error, /crash 3/)
  assert.equal(states(p).at(-1), 'unavailable')

  // Sticky: neither a reload nor another edit starts a child.
  await reload('unavailable')
  assert.equal((await bridge.change(p.client, 'gage/a.yml', 'x')).status, 503)
  assert.equal(server.children.length, spawned)
  p.close()
})

test('a reload takes its own start off the budget, and not an older crash’s', async () => {
  let now = 1_000_000
  const server = scriptedServer()
  const bridge = bridgeWith(server, { now: () => now })
  const start = async (at) => {
    now = 1_000_000 + at
    const p = page(bridge)
    await settle()
    assert.equal(states(p).at(-1), 'ready', `at ${at} ms`)
    return p
  }
  const crashAndLeave = async (p) => {
    server.last().die(1, null)
    await settle()
    p.close()
  }
  await crashAndLeave(await start(0))
  const reloaded = await start(50_000)
  reloaded.close()
  // The first crash is out of the window by now, and the reload was never in it.
  await crashAndLeave(await start(61_000))
  await crashAndLeave(await start(62_000))
  const last = await start(63_000)
  last.close()
})

test('the last page leaving stops the child; a shared buffer is closed only by its last holder', async () => {
  const server = scriptedServer()
  const bridge = bridgeWith(server)
  const a = page(bridge)
  const b = page(bridge)
  await a.next((e) => e.event === 'status' && e.data.state === 'ready')
  await bridge.change(a.client, 'gage/shared.yml', 'x')
  await bridge.change(b.client, 'gage/shared.yml', 'x')
  await bridge.change(a.client, 'gage/mine.yml', 'x')
  const child = server.last()

  a.close()
  await settle()
  const closed = child.received.filter((m) => m.method === 'textDocument/didClose').map((m) => m.params.textDocument.uri)
  assert.deepEqual(closed, ['file:///tmp/corpus/.yidam/corpus/gage/mine.yml'])
  assert.equal(bridge.isRunning, true, 'a page is still open')
  assert.equal(bridge.open, 1)

  b.close()
  await settle()
  assert.ok(child.received.some((m) => m.method === 'shutdown'), 'shutdown was not requested')
  assert.ok(child.received.some((m) => m.method === 'exit'), 'exit was not sent')
  assert.equal(child.alive, false)
  assert.equal(child.killed, false, 'a server that answers shutdown is not killed')
  assert.equal(bridge.isRunning, false)
})

test('a renamed draft releases its old name; a page cannot release what it never opened', async () => {
  const server = scriptedServer()
  const bridge = bridgeWith(server)
  const a = page(bridge)
  const b = page(bridge)
  await a.next((e) => e.event === 'status' && e.data.state === 'ready')
  await bridge.change(a.client, 'gage/ne.yml', 'x')
  await bridge.change(a.client, 'gage/shared.yml', 'x')
  await bridge.change(b.client, 'gage/shared.yml', 'x')
  const child = server.last()

  assert.equal(bridge.release(a.client, 'gage/ne.yml').ok, true)
  // Held by b as well: a's release does not close it.
  assert.equal(bridge.release(a.client, 'gage/shared.yml').ok, true)
  await settle()
  const closed = child.received.filter((m) => m.method === 'textDocument/didClose').map((m) => m.params.textDocument.uri)
  assert.deepEqual(closed, ['file:///tmp/corpus/.yidam/corpus/gage/ne.yml'])
  // Releasing twice, or a doc that was never opened, is not an error: the page's view of what
  // it holds may lag the bridge's, and the answer either way is "you hold nothing by that name".
  assert.equal(bridge.release(a.client, 'gage/ne.yml').ok, true)
  assert.equal(bridge.release('not-a-client', 'gage/ne.yml').status, 409)

  a.close()
  await settle()
  assert.equal(bridge.isRunning, true, 'b still holds the stream')
  b.close()
  await settle()
  assert.equal(bridge.isRunning, false)
})

test('a corpus that cannot be addressed is refused before a child is started', async () => {
  // No binary.
  {
    const server = scriptedServer()
    const bridge = new OverlayBridge({
      session: async () => ({ root: ROOT, binary: { command: null, reason: 'nothing on PATH' } }),
      report: graph,
      spawn: server.spawn,
      onProcessExit: () => {},
    })
    const p = page(bridge)
    const status = await p.next((e) => e.event === 'status' && e.data.state === 'unavailable')
    assert.match(status.data.detail, /no yidam binary: nothing on PATH/)
    assert.equal(server.children.length, 0)
    const r = await bridge.change(p.client, 'gage/a.yml', 'x')
    assert.equal(r.status, 503)
    p.close()
  }
  // A graph report with no corpus_dir — a binary older than the field.
  {
    const server = scriptedServer()
    const bridge = new OverlayBridge({
      session,
      report: async () => ({ ok: true, handshake: { ok: true }, report: { nodes: [] }, resolvedRoot: ROOT }),
      spawn: server.spawn,
      onProcessExit: () => {},
    })
    const p = page(bridge)
    const status = await p.next((e) => e.event === 'status' && e.data.state === 'unavailable')
    assert.match(status.data.detail, /did not report corpus_dir/)
    assert.equal(server.children.length, 0)
    p.close()
  }
})

test('the last page leaving while the corpus is located starts no child', async () => {
  const server = scriptedServer()
  let located
  let asked = 0
  const report = () => {
    asked += 1
    return new Promise((resolve) => (located = async () => resolve(await graph())))
  }
  const bridge = bridgeWith(server, { report })
  const gone = page(bridge)
  const unsent = bridge.change(gone.client, 'gage/a.yml', 'x')
  await settle()
  assert.equal(asked, 1, 'the page left before the corpus was asked for')
  gone.close()
  await located()
  const answer = await unsent
  await settle()
  assert.equal(answer.status, 503)
  assert.equal(server.children.length, 0, 'a child was started for nobody')

  // The next page gets a child of its own, and it is the first start.
  const p = page(bridge)
  const ready = await p.next((e) => e.event === 'status' && e.data.state === 'ready')
  assert.equal(ready.data.starts, 1)
  assert.equal(server.children.length, 1)
  p.close()
})

test('a page that arrives while the corpus is located keeps the start the last one left', async () => {
  const server = scriptedServer()
  let located
  const bridge = bridgeWith(server, {
    report: () => new Promise((resolve) => (located = async () => resolve(await graph()))),
  })
  const gone = page(bridge)
  await settle()
  gone.close()
  const p = page(bridge)
  const ready = p.next((e) => e.event === 'status' && e.data.state === 'ready')
  await located()
  await ready
  assert.equal(server.children.length, 1)
  assert.equal((await bridge.change(p.client, 'gage/a.yml', 'x')).ok, true)
  p.close()
})

test('the process-exit hook kills the child', async () => {
  const server = scriptedServer()
  let hook = null
  const bridge = bridgeWith(server, { onProcessExit: (h) => (hook = h) })
  const p = page(bridge)
  await p.next((e) => e.event === 'status' && e.data.state === 'ready')
  assert.equal(typeof hook, 'function')
  hook()
  await settle()
  assert.equal(server.last().killed, true)
  p.close()
})

test('sseEvent is one event name and one data line', () => {
  assert.equal(
    sseEvent({ event: 'verdict', data: { doc: 'a/b.yml', diagnostics: [], seq: 3 } }),
    'event: verdict\ndata: {"doc":"a/b.yml","diagnostics":[],"seq":3}\n\n',
  )
  // A message with a newline in it stays on one line: JSON escapes it.
  const text = sseEvent({ event: 'verdict', data: { doc: 'a/b.yml', diagnostics: [{ message: 'x\ny' }], seq: 4 } })
  assert.equal(text.split('\n').length, 4)
})

// ---------------------------------------------------------------------------------------------
// Random interleavings. Every ordering bug this bridge has had needed messages to cross in a way
// nobody wrote a test for, so these cross them by seed.

/** How many seeds. A failure names its seed. */
const RUNS = 400

const random = (seed) => () => {
  seed = (seed + 0x6d2b79f5) | 0
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed)
  t ^= t + Math.imul(t ^ (t >>> 7), 61 | t)
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296
}

/**
 * A finding that names its text, so a verdict says which text it is about. A `twin` also names
 * every other twin the server holds, so a change to one buffer alters another's findings.
 */
const findingsOf = (text, texts) => {
  if (text.startsWith('clean')) return []
  const twins = text.startsWith('twin') ? [...texts.values()].filter((t) => t.startsWith('twin')) : [text]
  return [{ ...DANGLING[0], message: twins.sort().join(' ') }]
}

/**
 * `lsp.rs` with the scheduling taken out: it judges everything it holds on every open, change and
 * close, and publishes only when no check panicked. Before `initialize` and after `shutdown` it
 * refuses a request and drops a notification, and `outOfTurn` keeps what it was sent then. Nothing
 * is read or written until the test calls `read` or `write`.
 */
function steppedServer() {
  const children = []
  const spawn = () => {
    const child = new EventEmitter()
    child.stdin = new PassThrough()
    child.stdout = new PassThrough()
    child.stderr = new PassThrough()
    child.alive = true
    child.inbox = []
    child.outbox = Buffer.alloc(0)
    child.texts = new Map()
    /** The buffers as they were when last judged, which is what a standing verdict is about. */
    child.judged = new Map()
    child.outOfTurn = []
    const published = new Set()
    const framer = new Framer()
    let unjudged = false
    let serving = false
    let shut = false
    const send = (message) => {
      child.outbox = Buffer.concat([child.outbox, frame({ jsonrpc: '2.0', ...message })])
    }
    const judge = () => {
      unjudged = [...child.texts.values()].some((text) => text.startsWith('panic'))
      if (unjudged) return
      child.judged = new Map(child.texts)
      const found = new Map([...child.texts].filter(([, text]) => findingsOf(text, child.texts).length > 0))
      for (const uri of new Set([...published, ...found.keys()])) {
        const diagnostics = found.has(uri) ? findingsOf(found.get(uri), child.texts) : []
        send({ method: 'textDocument/publishDiagnostics', params: { uri, diagnostics } })
      }
      published.clear()
      for (const uri of found.keys()) published.add(uri)
    }
    child.stdin.on('data', (chunk) => child.inbox.push(...framer.feed(chunk)))
    child.read = () => {
      const m = child.inbox.shift()
      const uri = m.params?.textDocument?.uri
      if (m.method === 'exit') {
        child.die()
      } else if (shut || serving === (m.method === 'initialize')) {
        child.outOfTurn.push(m.method)
        const error = { code: shut || serving ? -32600 : -32002, message: 'out of turn' }
        if (m.id !== undefined) send({ id: m.id, error })
      } else if (m.method === 'initialize') {
        serving = true
        send({ id: m.id, result: { capabilities: {} } })
      } else if (m.method === 'shutdown') {
        shut = true
        send({ id: m.id, result: null })
      } else if (m.method === 'textDocument/didOpen' || m.method === 'textDocument/didChange') {
        child.texts.set(uri, m.params.textDocument.text ?? m.params.contentChanges[0].text)
        judge()
      } else if (m.method === 'textDocument/didClose') {
        child.texts.delete(uri)
        judge()
      } else if (m.id !== undefined) {
        const error = { code: -32603, message: 'the last change was not judged' }
        send(m.method === '$/yidam/barrier' && unjudged ? { id: m.id, error } : { id: m.id, result: null })
      }
    }
    child.write = (bytes) => {
      const chunk = child.outbox.subarray(0, bytes)
      child.outbox = child.outbox.subarray(bytes)
      child.stdout.write(chunk)
    }
    child.die = () => {
      if (!child.alive) return
      child.alive = false
      child.inbox = []
      setImmediate(() => child.emit('exit', 1, null))
    }
    child.kill = () => child.die()
    children.push(child)
    return child
  }
  return { spawn, children }
}

async function interleave(seed) {
  const next = random(seed)
  const below = (n) => Math.floor(next() * n)
  const pick = (list) => list[below(list.length)]
  const server = steppedServer()
  let clock = 0
  // Far enough apart that the restart budget never ends a run.
  const bridge = bridgeWith(server, { now: () => (clock += 60_000) })
  const pages = []
  const latest = new Map()
  const asked = []
  let texts = 0
  let unanswered = 0

  const busy = () => server.children.filter((c) => c.alive && (c.inbox.length > 0 || c.outbox.length > 0))
  const step = () => {
    const live = busy()
    const roll = next()
    if (roll < 0.62 && live.length > 0) {
      const child = pick(live)
      // Reads come in runs and writes in pieces, so answers are batched, split and late.
      if (child.inbox.length > 0 && (child.outbox.length === 0 || next() < 0.6)) child.read()
      else child.write(next() < 0.6 ? child.outbox.length : 1 + below(child.outbox.length))
    } else if (roll < 0.82 && pages.length > 0) {
      const p = pick(pages)
      const doc = pick(['gage/a.yml', 'gage/b.yml'])
      const kind = next()
      const text = `${kind < 0.15 ? 'panic' : kind < 0.3 ? 'clean' : kind < 0.7 ? 'twin' : 'finding'}${(texts += 1)}`
      latest.set(doc, text)
      p.docs.add(doc)
      unanswered += 1
      asked.push(bridge.change(p.client, doc, text).finally(() => (unanswered -= 1)))
    } else if (roll < 0.87 && pages.length > 0) {
      const p = pick(pages)
      const doc = [...p.docs][0]
      if (doc !== undefined) {
        p.docs.delete(doc)
        bridge.release(p.client, doc)
      }
    } else if (roll < 0.91 && pages.length > 0) {
      pages.splice(below(pages.length), 1)[0].close()
    } else if (roll < 0.97 && pages.length < 2) {
      pages.push({ ...page(bridge), docs: new Set() })
    } else if (roll >= 0.97 && live.length > 0) {
      const child = pick(live)
      if (child.outbox.length > 0) child.write(below(child.outbox.length + 1))
      child.die()
    }
  }

  for (let i = 0; i < 150; i += 1) {
    step()
    await settle(1 + below(3))
  }
  for (let i = 0; i < 2000; i += 1) {
    for (const child of busy()) {
      while (child.alive && child.inbox.length > 0) child.read()
      if (child.alive && child.outbox.length > 0) child.write(child.outbox.length)
    }
    await settle(3)
    if (busy().length === 0 && unanswered === 0) break
  }
  assert.equal(unanswered, 0, `seed ${seed}: a request was never answered`)
  await Promise.all(asked)
  // `initialized` alone may come after `shutdown`, from a page that left during the handshake.
  const outOfTurn = server.children.flatMap((c) => c.outOfTurn).filter((m) => m !== 'initialized')
  assert.deepEqual(outOfTurn, [], `seed ${seed}: sent outside the session`)

  const running = bridge.isRunning
  const child = server.children.at(-1)
  for (const p of pages) {
    if (!running) {
      const state = p.events.filter((e) => e.event === 'status').at(-1).data.state
      assert.ok(['exited', 'unavailable'].includes(state), `seed ${seed}: no child, and the page was told ${state}`)
      continue
    }
    for (const doc of p.docs) {
      const text = latest.get(doc)
      const last = p.events.filter((e) => e.event !== 'status' && e.data.doc === doc).at(-1)
      assert.ok(last, `seed ${seed}: ${doc} was never answered for`)
      if (last.event === 'verdict') {
        assert.deepEqual(last.data.diagnostics, findingsOf(text, child.judged), `seed ${seed}: ${doc} holds ${text}`)
      } else {
        const panics = [...child.texts.values()].some((t) => t.startsWith('panic'))
        assert.ok(panics, `seed ${seed}: ${doc} is left unjudged and nothing panics`)
      }
    }
  }
  for (const p of pages) p.close()
  for (const c of server.children) c.die()
}

test(`${RUNS} seeded interleavings leave no stale verdict and no page on a dead child`, async () => {
  for (let seed = 1; seed <= RUNS; seed += 1) await interleave(seed)
})
