/**
 * The activation shell — deliberately thin.
 *
 * Everything worth testing lives in `./binary` and `./handshake`, neither of which imports
 * `vscode`. What is left here is wiring: read a setting, spawn a process, put a string in
 * the status bar.
 *
 * The rule that governs this file and every later one:
 *
 * > **TypeScript computes affordances. The CLI computes verdicts.**
 *
 * An affordance is a navigation or authoring convenience whose failure mode is *not
 * helping*. A verdict is a statement about whether the corpus is sound. Verdicts cross the
 * process boundary as JSON from the pinned binary; this extension renders them and never
 * derives them. A TypeScript re-implementation of the checks is the failure the whole RFC
 * set exists to close — one downstream project already wrote ~1,600 lines of it, in Python,
 * and it has drifted.
 */

import { execFile } from 'node:child_process'
import { promisify } from 'node:util'
import * as vscode from 'vscode'

import { pinPath, resolveBinary, type Resolution } from './binary.ts'
import { DARK, findClaims, LIGHT, shouldDecorate, TAGS, type Tag } from './claims.ts'
import { DEFAULT_OPTIONS, type Finding, type RepoCondition } from './diagnostics.ts'
import {
  hoverFor,
  lineOfTarget,
  nodeById,
  referencesTo,
  relationshipCandidates,
  resolveFrom,
  scaffold,
  scalarAt,
  slugify,
  sorted,
  targetCandidates,
  filterTextOf,
  matchedAlias,
  aliasLabel,
  type GraphReport,
} from './graph.ts'
import { quickFixes } from './quickfix.ts'
import { describe, readHandshake, type Handshake } from './handshake.ts'
import {
  runCorpusViews,
  runNeighbors,
  runRefViews,
  runReports,
  runVocabulary,
  type CorpusViews,
  type Outcome,
  type RefViews,
} from './report-run.ts'
import { render as renderNeighborhood, type NeighborsReport } from './neighborhood.ts'
import { Cached, debounce, headOid, spawn, type CacheKey } from './runner.ts'
import {
  readonlyUpdate,
  schemaDelta,
  TASKS,
  type SchemaSettings,
} from './settings.ts'
import {
  corpusTree,
  countLeaves,
  countNodes,
  filterMessage,
  healthTree,
  isTerminalSafeRef,
  localRef,
  openQuestionsTree,
  parseFilter,
  phasesTree,
  sanghaTree,
  statusLine,
  type Filter,
  type TreeNode,
} from './tree/model.ts'
import { terminalCommand } from './terminal.ts'
import { NodeTree } from './tree/provider.ts'
import {
  completions,
  inVerbPosition,
  marks,
  subjectLine,
  type VocabularyReport,
} from './vocabulary.ts'

const run = promisify(execFile)

interface State {
  resolution: Resolution
  handshake: Handshake | null
}

let state: State | null = null
let status: vscode.StatusBarItem
let diagnostics: vscode.DiagnosticCollection
let conditions: RepoCondition[] = []

/**
 * The published findings that carry a repair, each with the diagnostic it was published as.
 *
 * An editor asks for code actions every time the cursor moves, so the answer is read from
 * here and never from another lint.
 */
let fixable = new Map<Finding, vscode.Diagnostic>()
let summary: string | null = null

interface Views {
  corpus: NodeTree
  open: NodeTree
  phases: NodeTree
  health: NodeTree
  sangha: NodeTree
}
let views: Views | null = null

/** The `TreeView` handles, which are the only route to reveal, badge and message. */
type Handles = { [K in keyof Views]: vscode.TreeView<TreeNode> }
let handles: Handles | null = null

/**
 * The condition currently overriding every view's message, if any.
 *
 * Held because two writers share `message` and one of them is not on the report path: a
 * filter change can arrive long after a binary went missing, and it must not overwrite the
 * sentence explaining why the rows under it are stale.
 */
let viewMessage: string | undefined

/**
 * How the two views that grow with the corpus are narrowed, or null for all of it.
 *
 * In memory and gone with the window — see `Filter` in `tree/model.ts` for why this is not
 * a setting.
 */
let filter: Filter | null = null

/**
 * The last corpus reports rendered, held so that changing the filter re-renders rather than
 * re-runs. Narrowing a view is a question about display, and answering it by walking the
 * corpus again would both cost a subprocess and answer about a *newer* corpus than the one
 * the reader was looking at.
 */
let lastCorpus: CorpusViews | null = null

/**
 * Bumped by every save. The reports read the working tree, not the commit, so an OID
 * alone would serve a stale answer for every edit made before committing — which is most
 * of them.
 */
let generation = 0
const cache = new Cached<Outcome>()
const corpusViews = new Cached<CorpusViews>()

/**
 * Bumped by a ref change or a sangha edit, and by nothing else.
 *
 * `phases` costs three git processes per ref — 1.26s against a repository with 23
 * settled resolutions — so it must not ride the save path. See `report-run.ts`.
 */
let refGeneration = 0
const refViews = new Cached<RefViews>()

/**
 * The verb list, fetched once and re-fetched when the vendored prelude changes.
 *
 * Held rather than re-run per keystroke: the list is a property of the pinned binary and
 * the vendored `GRAPH.md`, neither of which moves while somebody types a commit message.
 * The *check* is per-message and does re-run — debounced.
 */
let vocabulary: VocabularyReport | null = null
let commitDiagnostics: vscode.DiagnosticCollection
let claimStyles: Map<Tag, vscode.TextEditorDecorationType> | null = null

/**
 * The corpus, as the CLI resolved it. Refreshed on the save path with the other reports.
 *
 * Held rather than fetched per keystroke: a completion list is a lookup in this, and
 * spawning a process on every character typed in a YAML file would be absurd.
 */
let graph: GraphReport | null = null

/** The neighbourhood panel, created on demand and reused. */
let neighborhood: vscode.WebviewPanel | null = null
let neighborhoodDepth = 1

export async function activate(context: vscode.ExtensionContext): Promise<void> {
  status = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 0)
  status.command = 'yidam.showHealth'
  context.subscriptions.push(status)

  diagnostics = vscode.languages.createDiagnosticCollection('yidam')
  commitDiagnostics = vscode.languages.createDiagnosticCollection('yidam-commit')
  context.subscriptions.push(diagnostics, commitDiagnostics)

  // The commit input is a real text document with language id `scminput`, so language
  // features register against it like any other.
  const SCM: vscode.DocumentSelector = { language: 'scminput' }
  context.subscriptions.push(
    vscode.languages.registerCompletionItemProvider(SCM, { provideCompletionItems: verbs }),
  )
  const checkCommit = debounce(debounceMs(), (doc: vscode.TextDocument) => void checkSubject(doc))
  context.subscriptions.push(
    vscode.workspace.onDidChangeTextDocument((e) => {
      if (e.document.languageId !== 'scminput') return
      checkCommit(e.document)
    }),
    vscode.workspace.onDidCloseTextDocument((doc) => {
      if (doc.languageId === 'scminput') commitDiagnostics.delete(doc.uri)
    }),
  )

  views = {
    corpus: new NodeTree(workspaceFolder),
    open: new NodeTree(workspaceFolder),
    phases: new NodeTree(workspaceFolder),
    health: new NodeTree(workspaceFolder),
    sangha: new NodeTree(workspaceFolder),
  }
  // The handles are kept, not dropped into the disposal array. `createTreeView` returns the
  // only route to `reveal`, `badge` and `message`, and discarding it left the extension
  // able to write rows and nothing else — no way to say where you are, how much is
  // outstanding, or why a box is empty.
  handles = {
    corpus: vscode.window.createTreeView('yidam.corpus', { treeDataProvider: views.corpus }),
    open: vscode.window.createTreeView('yidam.openQuestions', { treeDataProvider: views.open }),
    phases: vscode.window.createTreeView('yidam.phases', { treeDataProvider: views.phases }),
    health: vscode.window.createTreeView('yidam.health', { treeDataProvider: views.health }),
    sangha: vscode.window.createTreeView('yidam.sangha', { treeDataProvider: views.sangha }),
  }
  context.subscriptions.push(...Object.values(handles))
  // Stated rather than left unset, so the "clear the filter" button's absence is a fact
  // this extension asserted rather than a key nothing ever wrote.
  void vscode.commands.executeCommand('setContext', 'yidam.filtered', false)

  context.subscriptions.push(
    vscode.commands.registerCommand('yidam.showBinaryStatus', showStatus),
    vscode.commands.registerCommand('yidam.refreshDiagnostics', refreshAll),
    vscode.commands.registerCommand('yidam.refreshViews', refreshAll),
    vscode.commands.registerCommand('yidam.blessBaseline', blessBaseline),
    vscode.commands.registerCommand('yidam.checkoutPhase', checkoutPhase),
    vscode.commands.registerCommand('yidam.regen', () => task('regen')),
    vscode.commands.registerCommand('yidam.buildIndex', () => task('index-build')),
    vscode.commands.registerCommand('yidam.vendorStatus', () => task('yidam-vendor-status')),
    vscode.commands.registerCommand('yidam.showHealth', showHealth),
    vscode.commands.registerCommand('yidam.revealNode', revealNode),
    vscode.commands.registerCommand('yidam.filterViews', editFilter),
    vscode.commands.registerCommand('yidam.clearFilter', () => applyFilter(null)),
    vscode.commands.registerCommand('yidam.neighborhoodOf', showNeighborhoodOf),
    vscode.commands.registerCommand('yidam.newNodeIn', newNodeIn),
  )

  const debounced = debounce(debounceMs(), () => void report())
  context.subscriptions.push(
    // On save: the reports read the working tree, so this is when the answer changes.
    vscode.workspace.onDidSaveTextDocument((doc) => {
      if (!doc.uri.fsPath.includes('.yidam')) return
      // A sangha edit changes the sangha view and nothing the corpus reports say. Sending
      // it down the ref path keeps `phases` off the save path, which is the whole reason
      // the two groups exist.
      if (doc.uri.fsPath.includes('.yidam/sangha')) refGeneration += 1
      else generation += 1
      debounced()
    }),
    // On ref change: a checkout moves the corpus without touching a file.
    vscode.workspace.onDidChangeConfiguration((e) => {
      if (e.affectsConfiguration('yidam.lint.showBaselined')) {
        cache.invalidate()
        void report()
      }
    }),
  )

  // Re-check when the pin changes: `.yidam.toml` is what says which yidam governs this
  // corpus, so editing it is exactly when a stale resolution becomes wrong.
  const folder = workspaceFolder()
  if (folder) {
    // `.yidam.toml` says which yidam governs this corpus; the vendored GRAPH.md carries
    // the vocabulary's prose. Both are re-read on change — the second because
    // re-vendoring is exactly how `resolve`, `scope` and `adopt` arrived.
    const watcher = vscode.workspace.createFileSystemWatcher(
      new vscode.RelativePattern(folder, '{.yidam.toml,.yidam/.vendor/prelude/GRAPH.md}'),
    )
    watcher.onDidChange(() => void refresh())
    watcher.onDidCreate(() => void refresh())
    context.subscriptions.push(watcher)
  }
  context.subscriptions.push(
    vscode.workspace.onDidChangeConfiguration((e) => {
      if (e.affectsConfiguration('yidam.path')) void refresh()
    }),
  )

  const gitHead = folder
    ? vscode.workspace.createFileSystemWatcher(new vscode.RelativePattern(folder, '.git/HEAD'))
    : null
  if (gitHead) {
    gitHead.onDidChange(() => {
      refGeneration += 1
      void report()
    })
    context.subscriptions.push(gitHead)
  }

  // ── the three guards ──────────────────────────────────────────────────────
  claimStyles = createClaimStyles()
  context.subscriptions.push(...claimStyles.values())

  const redraw = debounce(80, () => decorateAll())
  context.subscriptions.push(
    vscode.window.onDidChangeVisibleTextEditors(() => redraw()),
    vscode.workspace.onDidChangeTextDocument(() => redraw()),
    vscode.window.onDidChangeActiveColorTheme(() => decorateAll()),
    vscode.workspace.onDidChangeConfiguration((e) => {
      if (e.affectsConfiguration('yidam.claims.decorate')) decorateAll()
      if (e.affectsConfiguration('yidam.vendor.protect')) void applyVendorGuard()
    }),
  )
  decorateAll()

  // Navigation over corpus YAML. Every provider is a lookup in the held graph plus a read
  // of the line under the cursor; none of them parses YAML and none decides a verdict.
  const CORPUS: vscode.DocumentSelector = { language: 'yaml', scheme: 'file' }
  context.subscriptions.push(
    vscode.languages.registerDefinitionProvider(CORPUS, { provideDefinition: definition }),
    vscode.languages.registerReferenceProvider(CORPUS, { provideReferences: references }),
    vscode.languages.registerHoverProvider(CORPUS, { provideHover: hover }),
    vscode.languages.registerCompletionItemProvider(
      CORPUS,
      { provideCompletionItems: corpusCompletion },
      ' ',
      '/',
      '.',
    ),
    vscode.commands.registerCommand('yidam.newNode', newNode),
    vscode.commands.registerCommand('yidam.neighborhood', showNeighborhood),
  )

  // Any file, not only corpus YAML: most repairs are to links and citations in Markdown.
  context.subscriptions.push(
    vscode.languages.registerCodeActionsProvider(
      { scheme: 'file' },
      { provideCodeActions: codeActions },
      { providedCodeActionKinds: [vscode.CodeActionKind.QuickFix] },
    ),
  )
  context.subscriptions.push(
    // The panel follows the editor: its subject is the node you are looking at.
    vscode.window.onDidChangeActiveTextEditor(() => void drawNeighborhood()),
  )

  context.subscriptions.push(
    vscode.tasks.registerTaskProvider('yidam', {
      provideTasks: miseTasks,
      resolveTask: () => undefined,
    }),
  )
  for (const t of TASKS) {
    context.subscriptions.push(
      vscode.commands.registerCommand(`yidam.task.${t.name}`, () => task(t.name)),
    )
  }
  context.subscriptions.push(
    vscode.commands.registerCommand('yidam.applySchemaSettings', () => applySchemas(true)),
  )

  await applyVendorGuard()
  await refresh()
  void applySchemas(false)
}

export function deactivate(): void {
  status?.dispose()
  diagnostics?.dispose()
  commitDiagnostics?.dispose()
  claimStyles?.forEach((d) => d.dispose())
}

// ── corpus navigation ─────────────────────────────────────────────────────────

function graphOf(corpus: CorpusViews): void {
  graph = corpus.graph
}

/** The corpus-relative id of a document, or null when it is not in the corpus. */
function nodeIdOf(uri: vscode.Uri): string | null {
  const folder = workspaceFolder()
  if (!folder || !graph) return null
  const prefix = `${folder}/${graph.corpus_dir}/`
  return uri.fsPath.startsWith(prefix) ? uri.fsPath.slice(prefix.length) : null
}

function uriOf(id: string): vscode.Uri | null {
  const folder = workspaceFolder()
  if (!folder || !graph) return null
  return vscode.Uri.file(`${folder}/${graph.corpus_dir}/${id}`)
}

/** The `target:` scalar under the cursor, resolved to a corpus id. */
function targetUnderCursor(
  document: vscode.TextDocument,
  position: vscode.Position,
): { id: string; scalar: NonNullable<ReturnType<typeof scalarAt>> } | null {
  const id = nodeIdOf(document.uri)
  if (id === null) return null
  const scalar = scalarAt(document.lineAt(position.line).text, position.character, 'target')
  if (!scalar) return null
  const resolved = resolveFrom(id, scalar.value)
  return resolved ? { id: resolved, scalar } : null
}

/**
 * Ctrl-click through an edge.
 *
 * Offered without an existence check. `exists` is the gate's answer, computed by the CLI
 * with the same two lines `dangling_edge` uses, and a second one here would be the drift the
 * whole contract exists to prevent — silently disagreeing about which edges are broken. When
 * the path is wrong VS Code says the file cannot be opened, which is a better signal than a
 * jump that quietly does nothing.
 */
function definition(
  document: vscode.TextDocument,
  position: vscode.Position,
): vscode.Location | null {
  const hit = targetUnderCursor(document, position)
  const uri = hit && uriOf(hit.id)
  return uri ? new vscode.Location(uri, new vscode.Position(0, 0)) : null
}

/**
 * Inbound edges — the traversal nothing surfaced.
 *
 * `used-by` covers catalog entries only, and `orphan-in` reports the *absence* of inbound
 * edges without ever naming the present ones. On a target scalar this answers about the
 * target; anywhere else in the file, about the file.
 */
async function references(
  document: vscode.TextDocument,
  position: vscode.Position,
): Promise<vscode.Location[]> {
  if (!graph) return []
  const subject = targetUnderCursor(document, position)?.id ?? nodeIdOf(document.uri)
  if (subject === null) return []
  const out: vscode.Location[] = []
  for (const ref of referencesTo(graph, subject)) {
    const uri = uriOf(ref.from)
    if (!uri) continue
    let line = 0
    try {
      line = lineOfTarget((await vscode.workspace.openTextDocument(uri)).getText(), ref.target)
    } catch {
      // The report says the file is there; if it cannot be opened, the top of it is still
      // the honest answer rather than dropping the reference.
    }
    out.push(new vscode.Location(uri, new vscode.Position(line, 0)))
  }
  return out
}

/** What is on the other end of this edge, without leaving the node. */
function hover(document: vscode.TextDocument, position: vscode.Position): vscode.Hover | null {
  if (!graph) return null
  const hit = targetUnderCursor(document, position)
  if (!hit) return null
  const text = hoverFor(graph, hit.id)
  if (!text) return null
  return new vscode.Hover(
    new vscode.MarkdownString(text),
    new vscode.Range(position.line, hit.scalar.start, position.line, hit.scalar.end),
  )
}

/** The relationship named on the nearest `relationship:` line of this link entry. */
function relationshipNear(document: vscode.TextDocument, line: number): string {
  for (let i = line; i >= 0 && i > line - 8; i -= 1) {
    const m = /^\s*(?:-\s*)?relationship:\s*(\S+)/.exec(document.lineAt(i).text)
    if (m) return m[1].replace(/^["']|["']$/g, '')
    // A new list entry above with no relationship yet — stop rather than borrow the
    // previous link's.
    if (i < line && /^\s*-\s*\w+:/.test(document.lineAt(i).text)) break
  }
  return ''
}

function corpusCompletion(
  document: vscode.TextDocument,
  position: vscode.Position,
): vscode.CompletionItem[] {
  const id = nodeIdOf(document.uri)
  if (!graph || id === null) return []
  const line = document.lineAt(position.line).text

  const onRelationship = /^\s*(?:-\s*)?relationship:/.test(line)
  const onTarget = /^\s*(?:-\s*)?target:/.test(line)
  if (!onRelationship && !onTarget) return []

  const node = nodeById(graph, id)
  const candidates = onRelationship
    ? relationshipCandidates(graph, node?.class ?? '')
    : targetCandidates(graph, id, relationshipNear(document, position.line))

  // Replace whatever is already typed after the key, so a partial path does not end up
  // concatenated with the completion.
  const written = scalarAt(line, position.character, onRelationship ? 'relationship' : 'target')
  const keyEnd = line.indexOf(':') + 1
  const range = new vscode.Range(
    position.line,
    written ? written.start : Math.min(keyEnd + 1, line.length),
    position.line,
    Math.max(position.character, written ? written.end : 0),
  )

  return sorted(candidates).map((c) => {
    const item = new vscode.CompletionItem(
      c.label,
      onRelationship ? vscode.CompletionItemKind.EnumMember : vscode.CompletionItemKind.File,
    )
    // An alias match is named in `detail`; the inserted text is still the path.
    const hit = onTarget ? matchedAlias(c, written?.value ?? '') : undefined
    item.detail = hit ? `${aliasLabel(hit)} · ${c.detail}` : c.detail
    if (onTarget && c.aliases?.length) item.filterText = filterTextOf(c)
    if (c.documentation) item.documentation = new vscode.MarkdownString(c.documentation)
    item.sortText = c.sortText
    item.range = range
    return item
  })
}

/**
 * Create a node, and refuse to create one without an edge.
 *
 * The link is asked for *before* the file is written, and cancelling at that step writes
 * nothing. A node with no outgoing edge is a lint error the moment it exists, so a command
 * that scaffolded one would be offering to break the gate — politely, with a wizard.
 */
/**
 * `preselected` skips the class prompt — the class the row was invoked on already answered
 * it. Ignored when the corpus has no such class, so a stale view cannot scaffold a node into
 * a class the ontology does not define.
 */
async function newNode(preselected?: string): Promise<void> {
  const folder = workspaceFolder()
  if (!folder || !graph) {
    void vscode.window.showWarningMessage('yidam: no corpus graph yet — is the binary resolved?')
    return
  }
  const g = graph

  const known = preselected && g.classes.some((c) => c.class === preselected)
  const cls = known
    ? { label: preselected }
    : await vscode.window.showQuickPick(
        g.classes.map((c) => ({ label: c.class, description: c.label, detail: c.description })),
        { title: 'New node — class', matchOnDetail: true },
      )
  if (!cls) return

  const label = await vscode.window.showInputBox({ title: 'New node — label', ignoreFocusOut: true })
  if (!label) return
  const name = await vscode.window.showInputBox({
    title: 'New node — filename',
    value: slugify(label),
    ignoreFocusOut: true,
    validateInput: (v) =>
      /^[a-z0-9]+(-[a-z0-9]+)*$/.test(v)
        ? undefined
        : 'kebab-case, lowercase. Filenames are identity — renaming one severs every edge into it.',
  })
  if (!name) return
  const description = await vscode.window.showInputBox({
    title: 'New node — description',
    prompt: 'The node\'s content. One concept, 2–10 sentences.',
    ignoreFocusOut: true,
  })
  if (!description) return

  const id = `${cls.label}/${name}.yml`
  const relationship = await vscode.window.showQuickPick(
    sorted(relationshipCandidates(g, cls.label)).map((c) => ({
      label: c.label,
      description: c.detail,
      detail: c.documentation,
    })),
    { title: 'New node — its first edge (required)', matchOnDetail: true },
  )
  if (!relationship) return
  const target = await vscode.window.showQuickPick(
    sorted(targetCandidates(g, id, relationship.label)).map((c) => ({
      label: c.label,
      description: c.detail,
      detail: c.aliases?.map((a) => a.name).join(' · '),
    })),
    { title: `New node — ${relationship.label} →`, matchOnDetail: true },
  )
  if (!target) return

  const uri = vscode.Uri.file(`${folder}/${g.corpus_dir}/${id}`)
  const body = scaffold(
    {
      class: cls.label,
      name,
      label,
      description,
      relationship: relationship.label,
      target: resolveFrom(id, target.label),
    },
    g.classes.find((c) => c.class === cls.label),
  )
  await vscode.workspace.fs.writeFile(uri, Buffer.from(body, 'utf8'))
  await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri))
}

// ── neighbourhood ─────────────────────────────────────────────────────────────

/**
 * A fresh nonce per render.
 *
 * The CSP admits exactly the one inline style and the one inline script this page carries,
 * and nothing else — no host, no scheme, no `unsafe-inline`. `export --format web` pins CDN
 * scripts; this surface holds the hermetic line the repository's CI does.
 */
function nonce(): string {
  const alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789'
  let out = ''
  for (let i = 0; i < 32; i += 1) out += alphabet[Math.floor(Math.random() * alphabet.length)]
  return out
}

/**
 * Select the row for the file being edited, in the Corpus view.
 *
 * A command rather than automatic on every editor change: auto-reveal moves the tree out
 * from under whoever is reading it, which is why VS Code ships `explorer.autoReveal` as a
 * setting rather than a behaviour. This is the same answer without the setting — ask and
 * you get it.
 */
async function revealNode(): Promise<void> {
  const editor = vscode.window.activeTextEditor
  const base = workspaceFolder()
  if (!editor || !base || !views || !handles) return
  const rel = editor.document.uri.fsPath.startsWith(`${base}/`)
    ? editor.document.uri.fsPath.slice(base.length + 1)
    : null
  if (!rel) return
  const node = views.corpus.find(rel)
  if (!node) {
    // Under a filter these are different facts, and stating the first would be wrong: the
    // node may well be in the index and hidden by a narrowing the reader applied themselves.
    void vscode.window.showInformationMessage(
      filter
        ? `yidam: no row for this file — the Corpus view is filtered to “${filter.query}”.`
        : 'yidam: this file is not a corpus node in the current index.',
    )
    return
  }
  await handles.corpus.reveal(node, { select: true, focus: false, expand: true })
}

/**
 * What each view says about itself when it has nothing to show.
 *
 * A blank box is indistinguishable from a working view of an empty corpus, and the reason is
 * usually neither — it is that no binary resolved, which the status bar says and the view
 * someone is actually looking at did not.
 */
function setViewMessages(message: string | undefined): void {
  viewMessage = message
  if (!handles) return
  for (const view of Object.values(handles)) view.message = message
}

/**
 * Counts worth seeing without opening the view. Cleared at zero rather than shown as 0.
 *
 * Counted over the corpus, never over the filter. A badge is a fact about the repository —
 * how much is outstanding — and one that fell to 3 because somebody narrowed a tree would
 * be the surface's only number that a display choice can move.
 */
function setBadges(open: number, newViolations: number): void {
  if (!handles) return
  handles.open.badge =
    open > 0 ? { value: open, tooltip: `${open} open question(s)` } : undefined
  handles.health.badge =
    newViolations > 0
      ? { value: newViolations, tooltip: `${newViolations} violation(s) not in the baseline` }
      : undefined
}

/**
 * Narrow the Corpus and Open questions views.
 *
 * A prompt rather than a setting, and transient rather than persisted: see `Filter` in
 * `tree/model.ts`. The other three views are left alone — Phases and Sangha are bounded by
 * how many branches a repository has, and Health is five rows by construction.
 */
async function editFilter(): Promise<void> {
  const query = await vscode.window.showInputBox({
    title: 'Filter the Corpus and Open questions views',
    prompt:
      'Text matches a label or a node path. `class:<name>` restricts by class and ' +
      '`is:open` keeps nodes carrying an open question. An empty box clears the filter.',
    value: filter?.query ?? '',
    ignoreFocusOut: true,
  })
  // `undefined` is escape and `''` is a box somebody emptied. Treating them alike would
  // make backing out of the prompt drop a filter nobody asked to drop.
  if (query === undefined) return
  applyFilter(parseFilter(query))
}

function applyFilter(next: Filter | null): void {
  filter = next
  void vscode.commands.executeCommand('setContext', 'yidam.filtered', next !== null)
  renderCorpusViews()
}

/**
 * The two views a filter narrows, rendered from the reports already in hand.
 *
 * Split out of `report()` because a filter changes neither the corpus nor any verdict, so
 * nothing here may run the binary. It is also the only writer of these two views' messages;
 * the paths where no binary resolved return before reaching it, and their message stands.
 */
function renderCorpusViews(): void {
  if (!views || !lastCorpus || !handles) return
  // A global condition outranks a filter. The rows below it are the last good report's and
  // the message says why; re-rendering them here would replace that sentence with a count.
  if (viewMessage !== undefined) return
  const index = lastCorpus.corpusIndex
  const open = lastCorpus.openQuestions
  const corpus = index && open
    ? corpusTree(index, open, undefined, filter, lastCorpus.catalogAudit)
    : []
  const questions = open ? openQuestionsTree(open, filter, index) : []
  views.corpus.replace(corpus)
  views.open.replace(questions)
  // `countNodes`, not `countLeaves`: a leaf in the Corpus view is a source now, and the
  // filter narrows nodes.
  handles.corpus.message = filterMessage(filter, countNodes(corpus), index?.nodes.length ?? 0)
  handles.open.message = filterMessage(
    filter,
    countLeaves(questions),
    open?.open_questions.length ?? 0,
  )
}

/**
 * The neighbourhood of a tree row.
 *
 * `drawNeighborhood` answers about the active editor, which is right for the palette and is
 * the whole behaviour of the panel. So this opens the row's file first — which is what
 * clicking the row does anyway — and lets the existing path answer. No second notion of
 * "the current node", which is the kind of state that starts disagreeing with itself.
 */
async function showNeighborhoodOf(node: unknown): Promise<void> {
  const file = (node as { file?: string } | null)?.file
  if (typeof file !== 'string' || file.length === 0) return
  const base = workspaceFolder()
  if (!base) return
  await vscode.window.showTextDocument(vscode.Uri.file(`${base}/${file}`), { preview: true })
  await showNeighborhood()
}

/** `New corpus node`, with the class taken from the row rather than asked for. */
async function newNodeIn(node: unknown): Promise<void> {
  const subject = (node as { subject?: string } | null)?.subject
  await newNode(typeof subject === 'string' && subject.length > 0 ? subject : undefined)
}

async function showNeighborhood(): Promise<void> {
  if (!neighborhood) {
    neighborhood = vscode.window.createWebviewPanel(
      'yidam.neighborhood',
      'yidam: neighbourhood',
      { viewColumn: vscode.ViewColumn.Beside, preserveFocus: true },
      { enableScripts: true, localResourceRoots: [] },
    )
    neighborhood.onDidDispose(() => {
      neighborhood = null
    })
    neighborhood.webview.onDidReceiveMessage(async (message: { type: string; node?: string; depth?: number }) => {
      if (message.type === 'open' && message.node) {
        const uri = uriOf(message.node)
        if (uri) await vscode.window.showTextDocument(uri, { preview: true })
        return
      }
      if (message.type === 'depth' && typeof message.depth === 'number') {
        neighborhoodDepth = message.depth
        await drawNeighborhood()
      }
    })
  }
  neighborhood.reveal(vscode.ViewColumn.Beside, true)
  await drawNeighborhood()
}

/** Redraw for whatever is in the active editor. Silent when the panel is closed. */
async function drawNeighborhood(): Promise<void> {
  if (!neighborhood) return
  const folder = workspaceFolder()
  const editor = vscode.window.activeTextEditor
  const id = editor ? nodeIdOf(editor.document.uri) : null

  let report: NeighborsReport | null = null
  if (folder && id !== null && state?.resolution.command) {
    report = await runNeighbors(state.resolution.command, folder, spawn, id, neighborhoodDepth)
  }
  const empty: NeighborsReport = {
    format_version: '1',
    yidam: { version: '', commit: '', features: [] },
    root: folder ?? '',
    corpus_dir: graph?.corpus_dir ?? '',
    node: '',
    class: '',
    label: '',
    description: '',
    depth: neighborhoodDepth,
    neighbors: [],
  }
  neighborhood.webview.html = renderNeighborhood(report ?? empty, nonce())
}

// ── claim tags ────────────────────────────────────────────────────────────────

/**
 * One decoration per tag, carrying both palettes.
 *
 * VS Code picks the arm; nothing here reads the theme to choose a colour. The theme is
 * consulted only to decide whether to decorate at all.
 */
function createClaimStyles(): Map<Tag, vscode.TextEditorDecorationType> {
  const styles = new Map<Tag, vscode.TextEditorDecorationType>()
  for (const tag of TAGS) {
    styles.set(
      tag,
      vscode.window.createTextEditorDecorationType({
        borderRadius: '3px',
        borderWidth: '1px',
        borderStyle: 'solid',
        light: {
          backgroundColor: LIGHT[tag].bg,
          color: LIGHT[tag].fg,
          borderColor: LIGHT[tag].border,
        },
        dark: {
          backgroundColor: DARK[tag].bg,
          color: DARK[tag].fg,
          borderColor: DARK[tag].border,
        },
      }),
    )
  }
  return styles
}

function decorateAll(): void {
  if (!claimStyles) return
  const on = shouldDecorate(
    vscode.window.activeColorTheme.kind,
    vscode.workspace.getConfiguration('yidam').get<boolean>('claims.decorate') ?? true,
  )
  for (const editor of vscode.window.visibleTextEditors) {
    const hits = on ? findClaims(editor.document.getText()) : []
    for (const [tag, style] of claimStyles) {
      editor.setDecorations(
        style,
        hits
          .filter((h) => h.tag === tag)
          .map((h) => new vscode.Range(h.line, h.start, h.line, h.end)),
      )
    }
  }
}

// ── the vendored prelude ──────────────────────────────────────────────────────

/**
 * Make `.yidam/.vendor/` read-only in fact rather than by convention.
 *
 * `AGENTS.md` says an edit there "is silently discarded on the next update", and nothing
 * enforced it. The failure is quiet and delayed: the edit works locally, survives review,
 * and disappears at the next `mise run yidam-vendor-update`.
 *
 * Workspace scope, and idempotent — `readonlyUpdate` returns null when the setting already
 * says this, so activation does not put a settings diff in every session.
 */
async function applyVendorGuard(): Promise<void> {
  const want = vscode.workspace.getConfiguration('yidam').get<boolean>('vendor.protect') ?? true
  const files = vscode.workspace.getConfiguration('files')
  const current = files.inspect<Record<string, boolean>>('readonlyInclude')?.workspaceValue
  const next = readonlyUpdate(current, want)
  if (next === null) return
  try {
    await files.update('readonlyInclude', next, vscode.ConfigurationTarget.Workspace)
  } catch {
    // No workspace to write to (a single loose folder, or a read-only settings file).
    // The guard is a convenience; failing to apply it must not fail activation.
  }
}

// ── schemas ───────────────────────────────────────────────────────────────────

/**
 * Offer to apply `yidam schema --settings`.
 *
 * It works today, and it is the entire editor story: a third-party extension, a manual
 * step at genesis, and a second manual step whenever the schema set changes. This makes the
 * copy-paste a notification with a button.
 *
 * Merged, never replaced — `yaml.schemas` is somewhere people put their own mappings.
 * `force` is the palette command, which says so even when nothing is stale.
 */
async function applySchemas(force: boolean): Promise<void> {
  const folder = workspaceFolder()
  if (!folder || !state?.resolution.command) return
  const r = await spawn(state.resolution.command, ['schema', '--settings'], folder)
  let desired: SchemaSettings
  try {
    desired = JSON.parse(r.stdout) as SchemaSettings
  } catch {
    return
  }
  const deltas = schemaDelta(desired, (key) => {
    const dot = key.lastIndexOf('.')
    return vscode.workspace
      .getConfiguration(key.slice(0, dot))
      .inspect<Record<string, unknown>>(key.slice(dot + 1))?.workspaceValue
  })
  if (deltas.length === 0) {
    if (force) void vscode.window.showInformationMessage('yidam: schema settings are current.')
    return
  }

  const apply = 'Apply'
  const count = deltas.reduce((n, d) => n + d.changed.length, 0)
  const choice = force
    ? apply
    : await vscode.window.showInformationMessage(
        `yidam: ${count} schema mapping(s) missing from this workspace's settings.`,
        { detail: deltas.flatMap((d) => d.changed).join('\n') },
        apply,
      )
  if (choice !== apply) return

  for (const d of deltas) {
    const dot = d.key.lastIndexOf('.')
    await vscode.workspace
      .getConfiguration(d.key.slice(0, dot))
      .update(d.key.slice(dot + 1), d.value, vscode.ConfigurationTarget.Workspace)
  }
}

// ── tasks ─────────────────────────────────────────────────────────────────────

/** The inherited `mise.yidam.toml` layer, reachable from `Run Task` and the palette. */
function miseTasks(): vscode.Task[] {
  const folder = vscode.workspace.workspaceFolders?.[0]
  if (!folder) return []
  return TASKS.map((t) => {
    const task = new vscode.Task(
      { type: 'yidam', task: t.name },
      folder,
      t.name,
      'yidam',
      new vscode.ShellExecution('mise', ['run', t.name]),
    )
    task.detail = t.title
    return task
  })
}

/**
 * Completion in the commit box, from the vocabulary the pinned binary reports.
 *
 * Offered only in the verb position — once `: ` is behind the cursor the user is writing
 * prose, and thirty verbs there is noise rather than help.
 */
function verbs(
  document: vscode.TextDocument,
  position: vscode.Position,
): vscode.CompletionItem[] {
  if (!vocabulary) return []
  const line = document.lineAt(position.line).text
  if (!inVerbPosition(line, position.character, position.line)) return []
  return completions(vocabulary).map((c) => {
    const item = new vscode.CompletionItem(c.label, vscode.CompletionItemKind.Keyword)
    item.detail = c.detail
    item.documentation = new vscode.MarkdownString(c.documentation)
    item.insertText = c.insertText
    item.sortText = c.sortText
    return item
  })
}

/** Check the subject line as it is typed, and publish what the CLI says about it. */
async function checkSubject(document: vscode.TextDocument): Promise<void> {
  const folder = workspaceFolder()
  if (!folder || !state?.resolution.command) return
  const subject = subjectLine(document.getText()).trim()
  if (subject.length === 0) {
    commitDiagnostics.delete(document.uri)
    return
  }
  const report = await runVocabulary(state.resolution.command, folder, spawn, subject)
  if (!report?.subject) {
    commitDiagnostics.delete(document.uri)
    return
  }
  commitDiagnostics.set(
    document.uri,
    marks(report.subject).map((m) => {
      const d = new vscode.Diagnostic(
        new vscode.Range(0, m.start, 0, m.end),
        m.message,
        severityOf(m.severity === 'error' ? 'error' : m.severity === 'warn' ? 'warning' : 'information'),
      )
      d.code = m.code
      d.source = 'yidam (vocabulary)'
      return d
    }),
  )
}

/** Drop every cached answer and ask again. One button, all five views. */
function refreshAll(): Promise<void> {
  cache.invalidate()
  corpusViews.invalidate()
  refViews.invalidate()
  return report()
}

function debounceMs(): number {
  return vscode.workspace.getConfiguration('yidam').get<number>('diagnostics.debounceMs') ?? 400
}

/** Run the reports and publish the result. Silent when there is no usable binary. */
async function report(): Promise<void> {
  const folder = workspaceFolder()
  if (!folder || !state?.resolution.command) {
    // Every view is about to stay blank, and until now none of them said why — the status
    // bar did, and the status bar is not where somebody staring at an empty Corpus tree is
    // looking.
    setViewMessages(
      state?.resolution.reason
        ? `yidam: no binary — ${state.resolution.reason}`
        : 'yidam: no binary resolved.',
    )
    setBadges(0, 0)
    return
  }
  const bin = state.resolution.command

  const showBaselined =
    vscode.workspace.getConfiguration('yidam').get<boolean>('lint.showBaselined') ??
    DEFAULT_OPTIONS.showBaselined

  const key: CacheKey = { oid: await headOid(folder, spawn), generation }
  const outcome = await cache.get(key, () =>
    runReports(bin, folder, { showBaselined }, spawn),
  )

  if (!outcome.ok) {
    // Contract skew mid-session: say so and stop asserting verdicts rather than
    // rendering a half-understood report.
    state.handshake = outcome.handshake
    conditions = []
    diagnostics.clear()
    fixable = new Map()
    setViewMessages('yidam: the binary does not speak this report contract.')
    setBadges(0, 0)
    render()
    return
  }

  conditions = outcome.mapped.conditions
  publish(folder, outcome.mapped.findings)

  const oid = key.oid
  const [corpus, refs] = await Promise.all([
    corpusViews.get({ oid, generation }, () => runCorpusViews(bin, folder, spawn)),
    refViews.get({ oid, generation: refGeneration }, () => runRefViews(bin, folder, spawn)),
  ])

  if (views) {
    lastCorpus = corpus
    views.phases.replace(refs.phases ? phasesTree(refs.phases) : [])
    graphOf(corpus)
    views.health.replace(
      healthTree({
        lint: outcome.lint,
        graph: outcome.graph,
        index: corpus.indexStatus,
        regen: corpus.regen,
        doctor: corpus.doctor,
      }),
    )
    views.sangha.replace(refs.sangha ? sanghaTree(refs.sangha) : [])
    // The sangha view is hidden until there is one, rather than showing an empty box in
    // every repository that governs itself individually.
    void vscode.commands.executeCommand(
      'setContext',
      'yidam.collective',
      refs.sangha?.collective ?? false,
    )
    setViewMessages(undefined)
    // After the blanket clear, so an active filter's line is not the one that gets cleared.
    renderCorpusViews()
    setBadges(
      corpus.openQuestions?.open_questions.length ?? 0,
      outcome.lint?.gate.new_violations ?? 0,
    )
  }

  summary = statusLine(corpus.status, corpus.indexStatus)
  render()
}

function publish(root: string, findings: Finding[]): void {
  diagnostics.clear()
  fixable = new Map()
  const byFile = new Map<string, vscode.Diagnostic[]>()
  for (const f of findings) {
    const line = Math.max(0, f.line - 1)
    const d = new vscode.Diagnostic(
      new vscode.Range(line, 0, line, Number.MAX_SAFE_INTEGER),
      f.message,
      severityOf(f.level),
    )
    d.code = f.code
    d.source = f.source
    // The rationale as hover — `--explain` without a second command.
    d.relatedInformation = []
    if (f.rationale) {
      d.relatedInformation.push(
        new vscode.DiagnosticRelatedInformation(
          new vscode.Location(vscode.Uri.file(`${root}/${f.file}`), new vscode.Position(line, 0)),
          f.rationale,
        ),
      )
    }
    // Faded, the way an unused import is: present, and not the thing to look at.
    if (f.baselined) d.tags = [vscode.DiagnosticTag.Unnecessary]
    if (f.edits) fixable.set(f, d)
    const list = byFile.get(f.file) ?? []
    list.push(d)
    byFile.set(f.file, list)
  }
  for (const [file, list] of byFile) {
    diagnostics.set(vscode.Uri.file(`${root}/${file}`), list)
  }
}

/**
 * The repairs `yidam lint` reported, offered one finding at a time.
 *
 * Which ones, and whether the text still takes them, is `quickFixes`'s to say. The editor
 * applies the edit, which is what keeps undo working. Nothing here writes a file.
 */
async function codeActions(
  document: vscode.TextDocument,
  range: vscode.Range,
  context: vscode.CodeActionContext,
): Promise<vscode.CodeAction[]> {
  const folder = workspaceFolder()
  if (!folder || fixable.size === 0) return []
  if (context.only && !context.only.contains(vscode.CodeActionKind.QuickFix)) return []

  const published = fixable
  const uriOfFile = (file: string) => vscode.Uri.file(`${folder}/${file}`)
  const isHere = (file: string) => uriOfFile(file).fsPath === document.uri.fsPath
  const lineText = async (file: string, line: number): Promise<string | undefined> => {
    try {
      // The open buffer where there is one, and the file on disk where there is not.
      const doc = isHere(file)
        ? document
        : await vscode.workspace.openTextDocument(uriOfFile(file))
      return line <= doc.lineCount ? doc.lineAt(line - 1).text : undefined
    } catch {
      return undefined
    }
  }

  const fixes = await quickFixes([...published.keys()], range, isHere, lineText)
  return fixes.map((fix) => {
    const action = new vscode.CodeAction(fix.title, vscode.CodeActionKind.QuickFix)
    const diagnostic = published.get(fix.finding)
    if (diagnostic) action.diagnostics = [diagnostic]
    action.edit = new vscode.WorkspaceEdit()
    for (const e of fix.edits) {
      const at = new vscode.Range(e.line - 1, e.start, e.line - 1, e.end)
      action.edit.replace(uriOfFile(e.path), at, e.replacement)
    }
    return action
  })
}

function severityOf(level: Finding['level']): vscode.DiagnosticSeverity {
  switch (level) {
    case 'error':
      return vscode.DiagnosticSeverity.Error
    case 'warning':
      return vscode.DiagnosticSeverity.Warning
    case 'information':
      return vscode.DiagnosticSeverity.Information
    case 'hint':
      return vscode.DiagnosticSeverity.Hint
  }
}

/**
 * The one action a stale baseline entry has.
 *
 * Run in a terminal rather than silently: blessing rewrites a committed record of the
 * corpus's debt, and it should be as visible as any other commit-shaped act.
 */
async function blessBaseline(): Promise<void> {
  const folder = workspaceFolder()
  const bin = state?.resolution.command
  if (!folder || !bin) {
    void vscode.window.showErrorMessage('Not blessing: no yidam binary has resolved.')
    return
  }
  const text = terminalCommand(bin, ['lint', '--bless'], vscode.env.shell)
  if (text === null) {
    void vscode.window.showErrorMessage(
      `Not blessing: ${JSON.stringify(bin)} has characters that are unsafe to type into a terminal. Run ${bin} lint --bless yourself.`,
    )
    return
  }
  const term = vscode.window.createTerminal({ name: 'yidam lint --bless', cwd: folder })
  term.sendText(text)
  term.show()
}

/**
 * The status bar's click target.
 *
 * Health when there is a corpus to be healthy; the binary dialog when there is not. The
 * status bar is one control and the question behind it changes: before a binary resolves,
 * "which yidam is this" is the only answer worth giving.
 */
async function showHealth(): Promise<void> {
  if (!state?.resolution.command || state.handshake?.ok === false) {
    await showStatus()
    return
  }
  await vscode.commands.executeCommand('yidam.health.focus')
}

/** Run a mise task where the user can watch it. */
function task(name: string): void {
  const term = vscode.window.createTerminal(`mise run ${name}`)
  term.sendText(`mise run ${name}`)
  term.show()
}

/**
 * Switching branch is confirmed, then run in a terminal.
 *
 * Not because a checkout is dangerous, but because a *click in a tree* moving the working
 * tree under an unsaved editor is a surprise. The confirmation is what makes the row safe
 * to click by accident; the terminal is what makes the result readable when git refuses.
 */
/**
 * `ref` is a string from the row's own click command, and a `TreeNode` from the context
 * menu — VS Code hands a `TreeDataProvider<T>` command the element, not the click arguments.
 */
async function checkoutPhase(ref: unknown): Promise<void> {
  if (typeof ref === 'object' && ref !== null && 'subject' in ref) {
    ref = (ref as { subject?: unknown }).subject
  }
  if (typeof ref !== 'string' || ref.length === 0) return
  const target = localRef(ref)
  if (!isTerminalSafeRef(target)) {
    void vscode.window.showErrorMessage(
      `Not switching: ${JSON.stringify(target)} has characters that are unsafe to type into a terminal. Run git switch yourself.`,
    )
    return
  }
  const go = 'Switch'
  const choice = await vscode.window.showWarningMessage(
    `Switch to ${target}?`,
    { modal: true, detail: 'Runs `git switch` in a terminal.' },
    go,
  )
  if (choice !== go) return
  const term = vscode.window.createTerminal(`git switch ${target}`)
  term.sendText(`git switch ${target}`)
  term.show()
}

function workspaceFolder(): string | null {
  const folders = vscode.workspace.workspaceFolders
  return folders && folders.length > 0 ? folders[0].uri.fsPath : null
}

async function refresh(): Promise<void> {
  const folder = workspaceFolder()
  if (!folder) return

  const configured = vscode.workspace.getConfiguration('yidam').get<string>('path') ?? ''
  const resolution = await resolveBinary({ configured, workspace: folder })

  let handshake: Handshake | null = null
  if (resolution.command) {
    handshake = await shakeHands(resolution.command, folder)
  }

  state = { resolution, handshake }
  vocabulary =
    resolution.command && handshake?.ok
      ? await runVocabulary(resolution.command, folder, spawn)
      : null
  render()
  await report()
}

/**
 * Ask the binary for the cheapest report there is and read only its envelope.
 *
 * `status` is used rather than `lint` because it walks the corpus once and gates on
 * nothing — the handshake must not depend on whether the corpus currently passes.
 */
async function shakeHands(command: string, cwd: string): Promise<Handshake> {
  try {
    const { stdout } = await run(command, ['status', '--format', 'json'], { cwd })
    return readHandshake(stdout)
  } catch (err) {
    // A nonzero exit still carries stdout for gating commands; `status` does not gate, so
    // reaching here means the binary failed to run at all.
    const e = err as { stdout?: string; stderr?: string }
    const stdout = typeof e.stdout === 'string' ? e.stdout : ''
    const stderr = typeof e.stderr === 'string' ? e.stderr : ''
    // A stale binary rejects `--format` outright: nothing on stdout, a usage message on
    // stderr, nonzero exit. Hand both streams over so that reads as contract skew rather
    // than as a broken install.
    if (stdout.trim().length > 0 || stderr.trim().length > 0) {
      return readHandshake(stdout, stderr)
    }
    return {
      ok: false,
      kind: 'not-json',
      message: `Could not run ${command}: ${(err as Error).message}`,
    }
  }
}

function render(): void {
  if (!state) return
  const { resolution, handshake } = state

  if (!resolution.command) {
    status.text = '$(warning) yidam: not found'
    status.tooltip = `${resolution.reason}\n\nVerdict features are disabled.`
    status.show()
    return
  }
  if (handshake && !handshake.ok) {
    status.text = '$(warning) yidam: contract skew'
    status.tooltip = handshake.message
    status.show()
    return
  }
  // The corpus summary once there is one; the handshake until then. A reader wants to know
  // how big the corpus is and how much of it is open — not which binary answered, which is
  // a question they ask once.
  const line = summary ?? describe(handshake!)
  const provenance = `${describe(handshake!)}\nResolved from ${resolution.reason}\n${resolution.command}`

  // Every condition alerts, because a condition is by definition something that has no file
  // to land on: a new violation reaches the Problems panel and needs nothing here, while
  // these are invisible unless the status bar says so. An expired baseline entry is the
  // sharpest case — its violation *is* in the panel, faded, as inherited debt — so before
  // the extension could read that field this line showed a green tick over a failing gate
  // (#657).
  if (conditions.length > 0) {
    status.text = `$(alert) ${line}`
    status.tooltip = `${conditions.map((c) => c.message).join('\n\n')}\n\n${provenance}`
    status.show()
    return
  }
  status.text = `$(check) ${line}`
  status.tooltip = provenance
  status.show()
}

/**
 * Not-found is a first-class state with exactly one action.
 *
 * Building the binary is offered as a terminal command rather than performed: the
 * extension does not get to decide which yidam governs a corpus, and running the build
 * where the user can watch it is the difference between a tool and a surprise.
 */
async function showStatus(): Promise<void> {
  if (!state) return
  const { resolution, handshake } = state

  if (!resolution.command) {
    const build = 'Run mise run yidam-build'
    const choice = await vscode.window.showWarningMessage(
      `yidam binary not found. ${resolution.reason}`,
      build,
    )
    if (choice === build) {
      const term = vscode.window.createTerminal('yidam-build')
      term.sendText('mise run yidam-build')
      term.show()
    }
    return
  }

  if (handshake && !handshake.ok) {
    const update = 'Run mise run yidam-vendor-update'
    const choice = await vscode.window.showWarningMessage(handshake.message, update)
    if (choice === update) {
      const term = vscode.window.createTerminal('yidam-vendor-update')
      term.sendText('mise run yidam-vendor-update')
      term.show()
    }
    return
  }

  const folder = workspaceFolder()
  await vscode.window.showInformationMessage(
    `${describe(handshake!)} — resolved from ${resolution.reason}.`,
    { modal: false, detail: `${resolution.command}\npin: ${folder ? pinPath(folder) : 'unknown'}` },
  )
}
