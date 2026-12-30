// yidam web agent — a corpus as a page.
// Design contract: yidam/design/ui_kits/web-agent/DESIGN.md
//
// No build step, no framework. The corpus arrives already read: the exporter writes its nodes,
// claims, edges and sources into the page (`export_web_data.rs`), and nothing here parses YAML.
// Every word of it is shown through `textContent`, never as markup.
//
// transformers.js, apache-arrow, and WebLLM are imported from the CDN URLs pinned in
// web.config.json, and only after the visitor asks: opening a page requests nothing from
// another host.

const config = JSON.parse(document.getElementById('web-config').textContent);
const corpus = JSON.parse(document.getElementById('corpus-data').textContent);

const $ = (id) => document.getElementById(id);
const el = (tag, cls, text) => {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  if (text !== undefined) node.textContent = text;
  return node;
};

const state = {
  nodes: new Map(corpus.nodes.map((n) => [n.id, { ...n, label: n.label || n.id.split('/').pop() }])),
  sources: new Map(corpus.sources.map((s) => [s.id, s])),
  incoming: new Map(), // id -> [{source, relationship}]
  index: null,         // {rows: [{path, class, label, text, vector}], dims}
  embedder: null,
  chat: { engine: null, status: 'off' },
  selected: null,
};
for (const node of state.nodes.values()) {
  for (const link of node.links) {
    if (link.kind !== 'node' && link.kind !== 'source') continue;
    if (!state.incoming.has(link.target)) state.incoming.set(link.target, []);
    state.incoming.get(link.target).push({ source: node.id, relationship: link.relationship });
  }
}

// The state of the corpus this page was written from. A link may be followed long after that, and
// the node it names may since have changed.
const REVISION = `revision ${config.commit}${corpus.uncommitted ? ' with uncommitted changes' : ''}`;

// ── status bar ──────────────────────────────────────────────────────

function setStatus() {
  const parts = [config.domain || 'corpus', `${state.nodes.size} nodes`];
  const model = config.embed_config?.model_id ?? 'unknown';
  parts.push(`index: ${state.index ? model : config.embed_config ? 'not loaded, keyword search' : 'absent'}`);
  parts.push(`webllm: ${state.chat.status}`);
  $('status').textContent = parts.join(' · ');
}

function boot() {
  $('header-domain').textContent = config.domain || 'yidam';
  if (config.domain) document.title = `${config.domain} — yidam`;
  $('header-provenance').textContent = `${REVISION} · genesis ${config.genesis} · ${state.nodes.size} nodes`;
  enterSearchState();
}

function fmtBytes(n) {
  return n > 1048576 ? `${(n / 1048576).toFixed(1)} MB` : `${(n / 1024).toFixed(1)} KB`;
}

// ── bundle: gunzip + untar, for the vector index alone ──────────────

async function gunzip(buffer) {
  const ds = new DecompressionStream('gzip');
  const stream = new Response(buffer).body.pipeThrough(ds);
  return new Uint8Array(await new Response(stream).arrayBuffer());
}

async function untar(view) {
  const files = new Map();
  const dec = new TextDecoder();
  let offset = 0;
  let entries = 0;
  while (offset + 512 <= view.length) {
    const nameField = view.subarray(offset, offset + 100);
    const nul = nameField.indexOf(0);
    const name = dec.decode(nul >= 0 ? nameField.subarray(0, nul) : nameField).trim();
    if (!name) break;
    const size = parseInt(dec.decode(view.subarray(offset + 124, offset + 136)).trim(), 8) || 0;
    const typeFlag = dec.decode(view.subarray(offset + 156, offset + 157));
    offset += 512;
    if (typeFlag === '0' || typeFlag === '\0' || typeFlag === '') {
      files.set(name, view.subarray(offset, offset + size));
    }
    offset += Math.ceil(size / 512) * 512;
    // Keep the main thread breathing on large bundles.
    if (++entries % 200 === 0) await new Promise((r) => setTimeout(r));
  }
  return files;
}

// ── prose: pure reading (#2659) ─────────────────────────────────────
//
// From this line to "end of the pure reading" nothing reads the DOM or the network.

// A reader of fenced blocks, given every line in order: whether the line is `shown`, whether it is
// a fence (`edge`), and whether the block before it `ended` with its list item. The Rust SDK's
// `Fences` (#3085, #3137), which says where it leaves Markdown.
function fenceReader() {
  const run = (t) => /^(`{3,}(?!.*`)|~{3,}|)(.*?)\s*$/s.exec(t).slice(1);
  let items = [];
  let open = null;
  let code = null;
  return (raw) => {
    let line = raw;
    while (line.includes('\t')) line = line.replace('\t', ' '.repeat(4 - (line.indexOf('\t') % 4)));
    let text = line.trimStart();
    if (!text) return { shown: !!open };
    let column = line.length - text.length;
    const inside = items.length;
    items = items.filter((item) => column >= item);
    const ended = !!open && items.length < inside;
    if (ended) open = null;
    if (open) {
      const [mark, rest] = run(text);
      const edge = mark[0] === open.mark[0] && mark.length >= open.mark.length && !rest && column <= open.deepest;
      if (edge) open = null;
      return { shown: true, edge };
    }
    if (code !== null && column >= code) return { shown: false, ended };
    code = null;
    let deepest = Infinity;
    for (let m; (m = /^([-+*]|\d{1,9}[.)])( +|$)/.exec(text)); text = text.slice(m[0].length)) {
      const item = column + m[1].length + 1;
      if (m[2].length > 4 || m[0] === text) {
        items.push(item);
        if (run(text.slice(m[0].length))[0]) code = item + 4;
        return { shown: false, ended };
      }
      column += m[0].length;
      items.push(column);
      deepest = column + 3;
    }
    const [mark] = run(text);
    if (mark) open = { mark, deepest };
    return { shown: !!open, edge: !!open, ended };
  };
}

// Prose as blocks: `{kind: 'p' | 'h' | 'li' | 'quote' | 'pre', text}`. Enough markdown for the
// paragraphs a corpus is written in. A shape it does not know stays a paragraph, words intact.
function proseBlocks(text) {
  const out = [];
  let open = null;
  let fence = null;
  const read = fenceReader();
  for (const line of text.split('\n')) {
    const { shown, edge, ended } = read(line);
    if (ended && fence) { out.push(fence); fence = null; }
    if (edge) {
      if (fence) { out.push(fence); fence = null; } else fence = { kind: 'pre', text: '' };
      open = null;
      continue;
    }
    if (shown) { fence.text += (fence.text ? '\n' : '') + line; continue; }
    const trimmed = line.trim();
    if (!trimmed) { open = null; continue; }
    let m;
    if ((m = /^#{1,6}\s+(.*)$/.exec(trimmed))) { out.push({ kind: 'h', text: m[1] }); open = null; continue; }
    if (trimmed.startsWith('|')) {
      if (open?.kind === 'pre') open.text += `\n${trimmed}`;
      else out.push(open = { kind: 'pre', text: trimmed });
      continue;
    }
    if ((m = /^(?:[-*]|\d+\.)\s+(.*)$/.exec(trimmed))) { out.push(open = { kind: 'li', text: m[1] }); continue; }
    const quote = /^>\s?(.*)$/.exec(trimmed);
    const kind = quote ? 'quote' : 'p';
    const words = quote ? quote[1] : trimmed;
    if (open && (open.kind === kind || (open.kind === 'li' && kind === 'p'))) open.text += ` ${words}`;
    else out.push(open = { kind, text: words });
  }
  if (fence) out.push(fence);
  return out;
}

// A line of prose as runs: `{kind: 'text' | 'claim' | 'strong' | 'em' | 'code' | 'link' | 'file', text}`.
// A `link` leads to another host. A `file` is a relative link, and `entryAt` says what it names.
// A target with any other scheme is not a link here, and stays as it was written.
function proseRuns(text) {
  const out = [];
  const RUN = /\[((?:verified|inference|open)(?:\s*[—–:-][^\]]*)?)\](?!\()|`([^`]+)`|\*\*(.+?)\*\*|(?<![\w*])\*([^\s*](?:[^*]*[^\s*])?)\*(?![\w*])|\[([^\]]+)\]\((https?:\/\/[^)\s]+)\)|!?\[([^\]]+)\]\((?!<?(?:[A-Za-z][\w+.-]*:|\/\/))(?:<([^>]+)>|([^)\s]+))(?:\s+"[^"]*")?\)/g;
  let from = 0;
  for (const m of text.matchAll(RUN)) {
    if (m.index > from) out.push({ kind: 'text', text: text.slice(from, m.index) });
    if (m[1]) out.push({ kind: 'claim', text: m[1] });
    else if (m[2]) out.push({ kind: 'code', text: m[2] });
    else if (m[3]) out.push({ kind: 'strong', text: m[3] });
    else if (m[4]) out.push({ kind: 'em', text: m[4] });
    else if (m[5]) out.push({ kind: 'link', text: m[5], href: m[6] });
    else out.push({ kind: 'file', text: m[7], path: m[8] ?? m[9] });
    from = m.index + m[0].length;
  }
  if (from < text.length) out.push({ kind: 'text', text: text.slice(from) });
  return out;
}

// The id of the entry a relative link names, read from the file of the entry `from`, or null where
// the path names no file an entry could be. The fragment is dropped: an entry opens whole.
function entryAt(from, path) {
  const file = /^catalog\/.+\.md$/.test(from) ? `.yidam/${from}` : `.yidam/corpus/${from}.yml`;
  const at = file.split('/').slice(0, -1);
  for (const part of path.split('#')[0].split('/')) {
    if (part === '..') { if (!at.length) return null; at.pop(); }
    else if (part && part !== '.') at.push(part);
  }
  const m = /^\.yidam\/(?:corpus\/(.+)\.yml|(catalog\/.+\.md))$/.exec(path.startsWith('/') ? '' : at.join('/'));
  return m ? m[1] ?? m[2] : null;
}

// ── end of the pure reading ─────────────────────────────────────────

// ── vector index ────────────────────────────────────────────────────

// The bundle beside the page is fetched for its index, and only once something needs one:
// search by meaning, or chat, whose answers are grounded in the rows it holds.
let semantic = null;
function loadSemantic(progress) {
  semantic ??= (async () => {
    progress('reading the vector index…');
    const answer = await fetch(config.bundle_path);
    if (!answer.ok) throw new Error(`${config.bundle_path}: HTTP ${answer.status}`);
    const files = await untar(await gunzip(await answer.arrayBuffer()));
    const arrow = files.get('index/corpus.arrow');
    if (!arrow) throw new Error('the bundle holds no vector index');
    await parseArrow(arrow);
    await initEmbedder(progress);
  })().catch((e) => {
    semantic = null;
    state.index = null;
    state.embedder = null;
    throw e;
  });
  return semantic;
}

const hostOf = (url) => new URL(url).host;

// The offer under the search box. Nothing is fetched until its button is pressed.
function offerSemantic() {
  if (!config.embed_config) return;
  const box = $('semantic');
  const model = config.embed_config.model_id;
  const button = el('button', 'ghost', 'Search by meaning');
  const note = el('span', 'note', `Downloads ${model} from huggingface.co and the code that runs it from ` +
    `${hostOf(config.cdn.transformers)}. Until then, search matches words.`);
  button.addEventListener('click', async () => {
    button.disabled = true;
    const progress = (text) => { note.textContent = text; };
    try {
      await loadSemantic(progress);
      button.remove();
      progress(`Searching by meaning with ${model}.`);
      runSearch();
    } catch (e) {
      button.disabled = false;
      progress(`Not available: ${e.message ?? e}. Search still matches words.`);
    }
    setStatus();
  });
  box.replaceChildren(button, note);
  box.classList.remove('hidden');
}

async function parseArrow(bytes) {
  const { tableFromIPC } = await import(config.cdn.arrow);
  const table = tableFromIPC(bytes.slice());
  const rows = [];
  const dims = table.getChild('vector')?.type?.listSize ?? 0;
  for (let i = 0; i < table.numRows; i++) {
    const row = table.get(i);
    rows.push({
      path: row.path, class: row.class, label: row.label, text: row.text,
      // A long node is several rows, one per passage (RFC-0060); 0 on an older index.
      passage: row.passage ?? 0,
      // The typed-property column (#1029); null on an index built before it existed, and
      // on a row whose node carries no ordered property.
      properties: row.properties ?? null,
      vector: Float32Array.from(row.vector.toArray()),
    });
  }
  state.index = { rows, dims };
}

async function initEmbedder(progress) {
  const ec = config.embed_config;
  progress(`loading ${ec.model_id}…`);
  const { pipeline } = await import(`${config.cdn.transformers}`);
  // The embed contract pins the weights file; quantized and fp32 exports of
  // the same model are ~1e-2 apart per element — dtype must match.
  const dtype = ec.model_file.includes('quantized') ? 'q8' : 'fp32';
  state.embedder = await pipeline('feature-extraction', ec.model_id, {
    dtype,
    progress_callback: (p) => {
      if (p.status === 'progress' && p.total) {
        progress(`downloading ${ec.model_id} · ${fmtBytes(p.loaded)} / ${fmtBytes(p.total)}`);
      }
    },
  });
}

async function embedQuery(text) {
  const ec = config.embed_config;
  const output = await state.embedder(text, { pooling: ec.pooling, normalize: ec.normalize });
  return output.data;
}

// ── search (state 3) ────────────────────────────────────────────────

function enterSearchState() {
  setStatus();
  renderOverview();
  renderBrowse();
  offerSemantic();
  initChatPanel();

  let debounce;
  $('query').addEventListener('input', () => {
    clearTimeout(debounce);
    debounce = setTimeout(runSearch, 250);
  });
  window.addEventListener('hashchange', route);
  route();
  if (!location.hash) $('query').focus();
}

// What the corpus holds, listed before anything is searched for: a group per class, then the
// catalog. A small corpus opens its groups; a large one fills a group when it is opened.
function renderBrowse() {
  const groups = new Map();
  for (const n of state.nodes.values()) {
    if (!groups.has(n.class)) groups.set(n.class, []);
    groups.get(n.class).push(n);
  }
  const ordered = [...groups].sort(([a], [b]) => (a < b ? -1 : 1));
  if (state.sources.size) ordered.push(['catalog sources', [...state.sources.values()]]);
  const small = state.nodes.size + state.sources.size <= GRAPH_LABEL_LIMIT;

  $('browse').replaceChildren(...ordered.map(([name, entries]) => {
    const box = el('details', 'browse-group');
    box.append(el('summary', null, `${name} · ${entries.length}`));
    const fill = () => {
      if (box.querySelector('ul')) return;
      const list = el('ul');
      for (const entry of entries.sort((a, b) => a.label.localeCompare(b.label))) {
        const item = el('li');
        item.append(linkTo(entry.id, entry.label));
        if (!state.sources.has(entry.id)) item.append(...standingMarkers(entry));
        list.append(item);
      }
      box.append(list);
    };
    box.addEventListener('toggle', () => box.open && fill());
    if (small) { fill(); box.open = true; }
    return box;
  }));
}

function standingMarkers(node) {
  return claimStandings(node)
    .filter((s) => s !== 'untagged')
    .map((s) => el('span', `marker ${s}`, `[${s}]`));
}

// How many nodes each class holds: `[class, count]`, by class.
function classCounts() {
  const counts = new Map();
  for (const n of state.nodes.values()) counts.set(n.class, (counts.get(n.class) ?? 0) + 1);
  return [...counts].sort();
}

function renderOverview() {
  const open = [...state.nodes.values()].filter((n) => n.open).length;
  const overview = $('overview');
  overview.replaceChildren();
  for (const [cls, count] of classCounts()) {
    overview.append(el('span', 'badge', `${cls} · ${count}`));
  }
  if (open) overview.append(el('span', 'badge open', `${open} open`));
}

// A query's words, as `rankByWords` looks for them. "Marburys?" is asking for "Marbury", so the
// punctuation around a word and a plural's or possessive's ending are dropped. A word that is all
// punctuation is kept: "?" finds the labels that open with one.
function queryTerms(query) {
  return query.toLowerCase().split(/\s+/).map((word) =>
    word.replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu, '').replace(/(?<=..\p{L})['’]?s$/u, '') || word);
}

// Every node with the share of the query's words it holds, best first.
function rankByWords(query) {
  const terms = queryTerms(query);
  return [...state.nodes.values()]
    .map((node) => {
      const haystack = `${node.label} ${node.text}`.toLowerCase();
      return { node, score: terms.filter((t) => haystack.includes(t)).length / terms.length };
    })
    .sort((a, b) => b.score - a.score);
}

const pathOf = (node) => `.yidam/corpus/${node.id}.yml`;

// The `limit` nodes that best answer `query`, by meaning once that is on and by words until
// then.
async function retrieve(query, limit) {
  if (state.index && state.embedder) {
    const qv = await embedQuery(query);
    // One entry per node, scored by its best passage, and cut after grouping (RFC-0060 §2.3).
    // Cutting rows first would let one long node fill every slot.
    const best = new Map();
    for (const r of state.index.rows) {
      let score = 0;
      for (let i = 0; i < r.vector.length; i++) score += r.vector[i] * qv[i];
      const seen = best.get(r.path);
      if (!seen || score > seen.score) best.set(r.path, { ...r, score });
    }
    return [...best.values()]
      .sort((a, b) => b.score - a.score || a.path.localeCompare(b.path))
      .slice(0, limit);
  }
  return rankByWords(query)
    .filter((r) => r.score > 0)
    .map(({ node, score }) => ({ path: pathOf(node), class: node.class, label: node.label,
                                 text: node.description ?? '', score }))
    .slice(0, limit);
}

async function runSearch() {
  const query = $('query').value.trim();
  const results = $('results');
  $('browse').classList.toggle('hidden', query !== '');
  if (!query) { results.replaceChildren(); return; }

  const ranked = await retrieve(query, 8);
  // A slower answer to an earlier query does not replace this one's.
  if ($('query').value.trim() !== query) return;
  results.replaceChildren();
  if (!ranked.length) results.append(el('div', 'note', 'No node matches.'));
  for (const r of ranked) {
    const id = /corpus\/(.+)\.yml$/.exec(r.path)?.[1] ?? r.path;
    const node = state.nodes.get(id);
    const card = linkTo(id, '', 'result-card');
    const top = el('div', 'top');
    top.append(el('span', 'label', r.label), el('span', 'score', r.score.toFixed(3)));
    card.append(top);
    const desc = el('div', 'desc');
    // The card is a link, so a link inside its text is shown as words, at any depth.
    const words = (run) => {
      if (run.kind === 'link') return document.createTextNode(run.text);
      return run.kind === 'file' ? wrap(el('span'), run.text, words) : renderRun(run, words);
    };
    const first = proseBlocks(node?.description || r.text)[0]?.text ?? '';
    wrap(desc, first, words);
    card.append(desc);
    const meta = el('div', 'meta');
    meta.append(el('span', 'badge', r.class));
    if (node) {
      const inc = state.incoming.get(id)?.length ?? 0;
      meta.append(el('span', 'links', `→ ${node.links.length} · ← ${inc}`));
    }
    card.append(meta);
    results.append(card);
  }
}

// ── node detail (state 4) ───────────────────────────────────────────

// Every entry has an address: `#<class>/<name>` for a node, `#catalog/<name>.md` for a source.
// Opening one sets the fragment and the fragment opens the panel, so the browser's back button,
// a bookmark and a link from elsewhere all work.
const addressOf = (id) => `#${id.split('/').map(encodeURIComponent).join('/')}`;

function openDetail(id) {
  if (location.hash === addressOf(id)) route();
  else location.hash = addressOf(id);
}

function route() {
  const raw = location.hash.slice(1);
  if (!raw) { $('panel').classList.remove('open'); return; }
  let id = raw;
  try { id = decodeURIComponent(raw); } catch { /* not an address this page wrote: show it as it is */ }
  showDetail(id);
}

function closePanel() {
  if (location.hash) location.hash = '';
  else route();
}

$('panel-close').addEventListener('click', closePanel);

function linkTo(id, text, cls) {
  const a = el('a', cls, text);
  a.href = addressOf(id);
  // The fragment does not change when the open entry is clicked again, and its panel may show chat.
  a.addEventListener('click', () => { if (location.hash === addressOf(id)) route(); });
  return a;
}

function showDetail(id) {
  const entry = state.nodes.get(id) ?? state.sources.get(id);
  $('panel').classList.add('open');
  switchTab('detail');
  $('panel').scrollTop = 0;

  const detail = $('detail');
  detail.replaceChildren();
  state.selected = entry ?? null;
  if (!entry) {
    detail.append(el('div', 'crumb', id), el('h2', null, 'Not in this corpus'),
      el('p', 'prose', 'No node or source has this address. It may have been renamed or removed since the link was made, ' +
        'or added since this page was.'),
      el('div', 'crumb', REVISION));
    return;
  }

  const isSource = state.sources.has(id);
  detail.append(el('div', 'crumb', (isSource ? id : `corpus/${id}`).split('/').join(' / ')));
  detail.append(el('div', 'crumb', REVISION));
  detail.append(el('h2', null, entry.label));
  const badges = el('div', 'badges');
  badges.append(el('span', 'badge', isSource ? 'catalog source' : entry.class));
  if (!isSource) badges.append(...standingMarkers(entry));
  detail.append(badges);

  if (entry.malformed) detail.append(el('p', 'note', `This file does not parse: ${entry.malformed}`));
  if (entry.description) detail.append(renderProse(entry.description));
  if (entry.properties?.length) detail.append(renderFields(entry.properties));
  if (entry.fields.length) detail.append(renderFields(entry.fields));
  if (isSource) detail.append(renderProse(entry.body));

  if (!isSource) renderLinks(detail, 'links to', entry.links);
  renderLinks(detail, isSource ? 'cited by' : 'linked from',
    (state.incoming.get(id) ?? []).map((l) => ({ ...l, kind: 'node', target: l.source })));
  if (!isSource) renderClaims(detail, entry.claims);
  detail.append(disclosure('the file as written', el('pre', null, entry.text)));

  if (!isSource && (state.chat.status === 'ready' || state.chat.status === 'available')) {
    const ask = el('button', 'ghost', 'Ask about this node');
    ask.addEventListener('click', () => {
      switchTab('chat');
      const input = $('chat-input');
      if (!input) return; // chat is not enabled yet: its consent card is what the tab shows
      input.value = `Tell me about ${entry.label}`;
      input.focus();
    });
    detail.append(ask);
  }
}

// Put a line of prose into `node`, drawing each run with `draw`.
function wrap(node, text, draw = renderRun) {
  node.append(...proseRuns(text).map((run) => draw(run)));
  return node;
}

// A run in the open panel. Everything the panel shows was written in the selected entry's file, so
// a relative link is read from there. `draw` draws the runs inside this one.
function renderRun(run, draw = renderRun) {
  if (run.kind === 'claim') return el('span', `marker ${run.text.split(/[^a-z]/)[0]}`, `[${run.text}]`);
  if (run.kind === 'link') return external(run.href, run.text);
  if (run.kind === 'file') {
    const id = entryAt(state.selected.id, run.path);
    const onPage = state.nodes.has(id) || state.sources.has(id);
    return wrap(onPage ? linkTo(id) : el('span'), run.text, draw);
  }
  if (run.kind === 'text') return document.createTextNode(run.text);
  if (run.kind === 'code') return el('code', null, run.text);
  return wrap(el(run.kind), run.text, draw);
}

function external(href, text) {
  const a = el('a', null, text);
  a.href = href;
  a.rel = 'noopener noreferrer';
  return a;
}

const BLOCK_TAGS = { p: 'p', h: 'h3', quote: 'blockquote', pre: 'pre' };

function renderProse(text) {
  const box = el('div', 'prose');
  let list = null;
  for (const block of proseBlocks(text)) {
    if (block.kind === 'li') {
      if (!list) box.append(list = el('ul'));
      list.append(wrap(el('li'), block.text));
      continue;
    }
    list = null;
    const node = el(BLOCK_TAGS[block.kind]);
    if (block.kind === 'pre') node.textContent = block.text;
    else wrap(node, block.text);
    box.append(node);
  }
  return box;
}

// Fields arrive as `{name, value}` in the order the author wrote them.
function renderFields(fields) {
  const dl = el('dl');
  for (const { name, value } of fields) {
    const dd = el('dd');
    dd.append(renderValue(value));
    dl.append(el('dt', null, name.replaceAll('_', ' ')), dd);
  }
  return dl;
}

function disclosure(title, ...content) {
  const box = el('details', 'browse-group');
  box.append(el('summary', null, title), ...content);
  return box;
}

// What the node asserts, as the CLI counts it: each statement with its standing.
function renderClaims(container, claims) {
  if (!claims.length) return;
  const list = el('ul');
  for (const claim of claims) {
    const row = el('li');
    const tag = claim.qualifier ? `${claim.standing} — ${claim.qualifier}` : claim.standing;
    row.append(el('span', `marker ${claim.standing}`, `[${tag}]`),
      document.createTextNode(` ${claim.scope === 'node' ? `the node, by its ${claim.text}` : claim.text}`));
    list.append(row);
  }
  container.append(disclosure(`claims · ${claims.length}`, list));
}

function renderValue(value) {
  if (Array.isArray(value)) {
    if (!value.length) return document.createTextNode('none');
    const list = el('ul');
    for (const item of value) {
      const li = el('li');
      li.append(renderValue(item));
      list.append(li);
    }
    return list;
  }
  if (value === null) return document.createTextNode('—');
  if (typeof value === 'object') return renderFields(Object.entries(value).map(([name, v]) => ({ name, value: v })));
  if (typeof value !== 'string') return document.createTextNode(String(value));
  if (/^https?:\/\/[^\s{}]+$/.test(value)) return external(value, value);
  if (value.trim().includes('\n')) return renderProse(value);
  return wrap(el('span'), value);
}

// A node's edges as rows, each naming its relationship and what is at the other end.
function renderLinks(container, title, links) {
  if (!links.length) return;
  container.append(el('div', 'section-label', `${title} · ${links.length}`));
  const list = el('ul', 'edges');
  for (const link of links) {
    const row = el('li');
    row.append(el('span', 'rel', link.relationship ?? '(no relationship)'));
    if (link.kind === 'node') row.append(linkTo(link.target, state.nodes.get(link.target).label));
    else if (link.kind === 'source') row.append(linkTo(link.target, state.sources.get(link.target).label));
    else row.append(el('span', null, link.kind === 'class' ? `${link.target} (class)` : link.target));
    if (link.fields?.length) row.append(renderFields(link.fields));
    list.append(row);
  }
  container.append(list);
}

// ── corpus graph: pure layout (#1671) ───────────────────────────────
//
// From this line to "end of the pure layout" nothing reads the DOM, the clock, the network or
// a random source. `yidam/cli/tests/gates/web_export_graph.rs` cuts this span out of the file
// and runs it under node: the same bundle must give the same drawing on every load.

// The standings a node's claims are made at, as the CLI read them, and `open` where it counts
// the node as carrying an open question. A node with no claim is `untagged`.
const GRAPH_STANDINGS = ['verified', 'inference', 'open', 'untagged'];

function claimStandings(node) {
  const found = ['verified', 'inference', 'open'].filter((s) =>
    node.claims.some((c) => c.standing === s) || (s === 'open' && node.open));
  return found.length ? found : ['untagged'];
}

// The weakest standing a node carries picks its shape: open, then inference, then verified.
function primaryStanding(standings) {
  for (const s of ['open', 'inference', 'verified']) if (standings.includes(s)) return s;
  return 'untagged';
}

const byId = (a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0);
const edgeKey = (e) => `${e.source}\n${e.target}`;
const byEdge = (a, b) => (edgeKey(a) < edgeKey(b) ? -1 : edgeKey(a) > edgeKey(b) ? 1 : 0);

// The nodes the filters keep, and the links between two kept nodes. A node is kept when its
// class is checked and any one of its standings is. A link is undirected here, counted once,
// and dropped with either end — so a node whose neighbours are all filtered out is isolated.
function filterGraph(nodes, classes, standings) {
  const kept = new Map();
  for (const n of nodes) {
    if (!classes.has(n.class)) continue;
    const st = claimStandings(n);
    if (!st.some((s) => standings.has(s))) continue;
    kept.set(n.id, { id: n.id, class: n.class, label: n.label, standings: st,
                     standing: primaryStanding(st), links: n.links });
  }
  const seen = new Set();
  const edges = [];
  for (const n of kept.values()) {
    for (const l of n.links) {
      if (l.target === n.id || !kept.has(l.target)) continue;
      const [source, target] = n.id < l.target ? [n.id, l.target] : [l.target, n.id];
      const key = `${source}\n${target}`;
      if (seen.has(key)) continue;
      seen.add(key);
      edges.push({ source, target });
    }
  }
  edges.sort(byEdge);
  const out = [...kept.values()].map(({ links, ...rest }) => rest).sort(byId);
  return { nodes: out, edges };
}

// The relaxation's whole budget, fixed rather than run to convergence: at most
// GRAPH_ITERATIONS passes, each looking at no more than GRAPH_NEIGHBOUR_CAP nearby nodes per
// node plus every link once. Work is linear in nodes and links, whatever the corpus.
const GRAPH_ITERATIONS = 40;
const GRAPH_NEIGHBOUR_CAP = 32;
const GRAPH_SPACING = 22;
const GOLDEN_ANGLE = Math.PI * (3 - Math.sqrt(5));

// Positions for a filtered graph. Linked nodes start on one sunflower spiral per class, the
// classes spaced round a circle, then relax under neighbour repulsion and link springs.
// Isolated nodes are not relaxed: they sit in their own band below, grouped by class.
// Input order does not matter, since every pass walks nodes by id and links by their ends.
function layoutGraph(nodes, links) {
  const S = GRAPH_SPACING;
  const sorted = [...nodes].sort(byId);
  const edges = [...links].sort(byEdge);
  const degree = new Map(sorted.map((n) => [n.id, 0]));
  for (const e of edges) {
    degree.set(e.source, degree.get(e.source) + 1);
    degree.set(e.target, degree.get(e.target) + 1);
  }
  const linked = sorted.filter((n) => degree.get(n.id) > 0);
  const isolated = sorted.filter((n) => degree.get(n.id) === 0)
    .sort((a, b) => (a.class < b.class ? -1 : a.class > b.class ? 1 : byId(a, b)));

  const n = linked.length;
  const index = new Map(linked.map((node, i) => [node.id, i]));
  const xs = new Float64Array(n);
  const ys = new Float64Array(n);
  const home = new Int32Array(n);
  const classes = [...new Set(linked.map((node) => node.class))].sort();
  const ring = classes.length > 1 ? S * (2 + 0.9 * Math.sqrt(n)) : 0;
  const centres = classes.map((_, i) => {
    const a = (2 * Math.PI * i) / classes.length - Math.PI / 2;
    return [ring * Math.cos(a), ring * Math.sin(a)];
  });
  const seen = new Map();
  linked.forEach((node, i) => {
    const c = classes.indexOf(node.class);
    const k = seen.get(c) ?? 0;
    seen.set(c, k + 1);
    const r = S * 0.8 * Math.sqrt(k + 0.5);
    xs[i] = centres[c][0] + r * Math.cos(k * GOLDEN_ANGLE);
    ys[i] = centres[c][1] + r * Math.sin(k * GOLDEN_ANGLE);
    home[i] = c;
  });
  const ea = Int32Array.from(edges, (e) => index.get(e.source));
  const eb = Int32Array.from(edges, (e) => index.get(e.target));

  const cell = 2 * S;
  const reach2 = cell * cell;
  const dx = new Float64Array(n);
  const dy = new Float64Array(n);
  let pairChecks = 0;
  for (let it = 0; it < GRAPH_ITERATIONS && n > 1; it++) {
    const temp = S * (1.5 * (1 - it / GRAPH_ITERATIONS) + 0.05);
    dx.fill(0);
    dy.fill(0);
    const grid = new Map();
    for (let i = 0; i < n; i++) {
      const key = Math.floor(xs[i] / cell) * 1000003 + Math.floor(ys[i] / cell);
      const bucket = grid.get(key);
      if (bucket) bucket.push(i); else grid.set(key, [i]);
    }
    for (let i = 0; i < n; i++) {
      const gx = Math.floor(xs[i] / cell);
      const gy = Math.floor(ys[i] / cell);
      let checked = 0;
      for (let ox = -1; ox <= 1 && checked < GRAPH_NEIGHBOUR_CAP; ox++) {
        for (let oy = -1; oy <= 1 && checked < GRAPH_NEIGHBOUR_CAP; oy++) {
          const bucket = grid.get((gx + ox) * 1000003 + gy + oy);
          if (!bucket) continue;
          for (const j of bucket) {
            if (j === i) continue;
            if (checked >= GRAPH_NEIGHBOUR_CAP) break;
            checked++;
            let vx = xs[i] - xs[j];
            let vy = ys[i] - ys[j];
            let d2 = vx * vx + vy * vy;
            if (d2 > reach2) continue;
            if (d2 < 1e-6) { vx = i < j ? -0.1 : 0.1; vy = 0.05; d2 = 0.0125; }
            const f = (S * S) / d2;
            dx[i] += vx * f;
            dy[i] += vy * f;
          }
        }
      }
      pairChecks += checked;
      // A weak pull home keeps each class a cluster and stops a component drifting off.
      dx[i] += 0.02 * (centres[home[i]][0] - xs[i]);
      dy[i] += 0.02 * (centres[home[i]][1] - ys[i]);
    }
    for (let e = 0; e < ea.length; e++) {
      const a = ea[e];
      const b = eb[e];
      const vx = xs[b] - xs[a];
      const vy = ys[b] - ys[a];
      const d = Math.sqrt(vx * vx + vy * vy) || 1;
      const f = (0.3 * (d - 1.5 * S)) / d;
      dx[a] += vx * f; dy[a] += vy * f;
      dx[b] -= vx * f; dy[b] -= vy * f;
    }
    for (let i = 0; i < n; i++) {
      const len = Math.sqrt(dx[i] * dx[i] + dy[i] * dy[i]);
      if (len > temp) { dx[i] *= temp / len; dy[i] *= temp / len; }
      xs[i] += dx[i];
      ys[i] += dy[i];
    }
  }

  const margin = S;
  let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
  for (let i = 0; i < n; i++) {
    minX = Math.min(minX, xs[i]); maxX = Math.max(maxX, xs[i]);
    minY = Math.min(minY, ys[i]); maxY = Math.max(maxY, ys[i]);
  }
  if (!n) { minX = minY = 0; maxX = maxY = 0; }
  const width = Math.max(maxX - minX + 2 * margin, 24 * S);
  const round = (v) => Math.round(v * 10) / 10;
  const placed = linked.map((node, i) => ({
    id: node.id, x: round(xs[i] - minX + margin), y: round(ys[i] - minY + margin), isolated: false,
  }));

  // The isolated band: a row per class, wrapped to the drawing's width.
  const band = n ? maxY - minY + 3 * margin : margin;
  const perRow = Math.max(1, Math.floor((width - 2 * margin) / (S * 1.2)));
  let y = band + S;
  let last = null;
  let col = 0;
  for (const node of isolated) {
    if (last !== null && (node.class !== last || col >= perRow)) { y += S * 1.2; col = 0; }
    last = node.class;
    placed.push({ id: node.id, x: round(margin + col * S * 1.2), y: round(y), isolated: true });
    col++;
  }
  const height = isolated.length ? y + margin : band;
  return {
    nodes: placed, edges, width: round(width), height: round(height),
    isolatedTop: isolated.length ? round(band) : null,
    work: { iterations: n > 1 ? GRAPH_ITERATIONS : 0, pairChecks, links: edges.length },
  };
}

// The outline drawn for a standing, so that a standing reads by shape as well as by colour.
function standingShape(standing, x, y, r) {
  switch (standing) {
    case 'verified':
      return `M${x - r} ${y}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0Z`;
    case 'inference':
      return `M${x} ${y - r * 1.2}L${x + r * 1.2} ${y}L${x} ${y + r * 1.2}L${x - r * 1.2} ${y}Z`;
    case 'open':
      return `M${x - r} ${y - r}h${2 * r}v${2 * r}h${-2 * r}Z`;
    default:
      return `M${x} ${y - r * 1.2}L${x + r * 1.1} ${y + r * 0.8}L${x - r * 1.1} ${y + r * 0.8}Z`;
  }
}

// ── end of the pure layout ──────────────────────────────────────────

const SVG_NS = 'http://www.w3.org/2000/svg';
const svgEl = (name, attrs, text) => {
  const node = document.createElementNS(SVG_NS, name);
  for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, v);
  if (text !== undefined) node.textContent = text;
  return node;
};

const graphView = { classes: null, standings: null };

// Labels are drawn beside the shapes only while the drawing is small enough to read them;
// past that each node still names itself in its tooltip and to assistive technology.
const GRAPH_LABEL_LIMIT = 150;

function renderGraph() {
  const graph = $('graph');
  const all = [...state.nodes.values()];
  if (!graphView.classes) {
    graphView.classes = new Set(all.map((n) => n.class));
    graphView.standings = new Set(GRAPH_STANDINGS);
  }
  graph.replaceChildren();

  const classCounts = new Map();
  const standingCounts = new Map(GRAPH_STANDINGS.map((s) => [s, 0]));
  for (const n of all) {
    classCounts.set(n.class, (classCounts.get(n.class) ?? 0) + 1);
    for (const s of claimStandings(n)) standingCounts.set(s, standingCounts.get(s) + 1);
  }

  const filters = el('div', 'graph-filters');
  const fieldset = (legend, values, chosen, counts, glyph) => {
    const box = el('fieldset', 'graph-filter');
    box.append(el('legend', null, legend));
    for (const value of values) {
      const label = el('label');
      const input = el('input');
      input.type = 'checkbox';
      input.checked = chosen.has(value);
      input.addEventListener('change', () => {
        if (input.checked) chosen.add(value); else chosen.delete(value);
        renderGraph();
        $(`graph-filter-${legend}-${value}`)?.focus();
      });
      input.id = `graph-filter-${legend}-${value}`;
      label.append(input);
      if (glyph) label.append(glyph(value));
      label.append(document.createTextNode(`${value} · ${counts.get(value) ?? 0}`));
      box.append(label);
    }
    return box;
  };
  const glyph = (standing) => {
    const icon = svgEl('svg', { class: 'graph-glyph', viewBox: '0 0 14 14', width: 14, height: 14, 'aria-hidden': 'true' });
    icon.append(svgEl('path', { class: `shape ${standing}`, d: standingShape(standing, 7, 7, 4.5) }));
    return icon;
  };
  filters.append(
    fieldset('class', [...classCounts.keys()].sort(), graphView.classes, classCounts),
    fieldset('standing', GRAPH_STANDINGS, graphView.standings, standingCounts, glyph),
  );
  graph.append(filters);

  const { nodes, edges } = filterGraph(all, graphView.classes, graphView.standings);
  const layout = layoutGraph(nodes, edges);
  const isolatedCount = layout.nodes.filter((p) => p.isolated).length;
  const summary = `${nodes.length} of ${all.length} nodes · ${edges.length} links · ${isolatedCount} isolated`;
  graph.append(el('div', 'graph-summary', summary));
  if (!nodes.length) return;

  const svg = svgEl('svg', {
    id: 'corpus-graph', viewBox: `0 0 ${layout.width} ${layout.height}`, role: 'group',
    'aria-label': `Corpus graph: ${summary}. Each node is a link to its detail.`,
    // Never drawn larger than its layout, so a small corpus's labels stay at label size.
    style: `max-width: ${layout.width}px`,
  });
  svg.append(svgEl('title', {}, 'Corpus graph'));
  const at = new Map(layout.nodes.map((p) => [p.id, p]));
  let d = '';
  for (const e of edges) {
    const a = at.get(e.source);
    const b = at.get(e.target);
    d += `M${a.x} ${a.y}L${b.x} ${b.y}`;
  }
  if (d) svg.append(svgEl('path', { class: 'graph-edges', d, 'aria-hidden': 'true' }));
  if (layout.isolatedTop !== null) {
    svg.append(svgEl('text', { class: 'graph-band', x: GRAPH_SPACING, y: layout.isolatedTop,
                               'aria-hidden': 'true' }, `isolated · ${isolatedCount}`));
  }

  const meta = new Map(nodes.map((n) => [n.id, n]));
  const labelled = layout.nodes.length <= GRAPH_LABEL_LIMIT;
  for (const p of layout.nodes) {
    const node = meta.get(p.id);
    const name = `${node.label} — ${node.class}, ${node.standings.join(' and ')}` +
      (p.isolated ? ', isolated' : '');
    const g = svgEl('g', { class: `graph-node${p.isolated ? ' isolated' : ''}`, tabindex: 0,
                           role: 'link', 'aria-label': name });
    g.append(svgEl('title', {}, name));
    g.append(svgEl('path', { class: `shape ${node.standing}`, d: standingShape(node.standing, p.x, p.y, 5) }));
    if (labelled) {
      g.append(svgEl('text', { class: 'graph-label', x: p.x + 8, y: p.y + 3 }, node.label.slice(0, 28)));
    }
    g.addEventListener('click', () => openDetail(p.id));
    g.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); openDetail(p.id); }
    });
    svg.append(g);
  }
  graph.append(svg);
}

function switchView(name) {
  $('view-search').classList.toggle('active', name === 'search');
  $('view-graph').classList.toggle('active', name === 'graph');
  $('search-view').classList.toggle('hidden', name !== 'search');
  $('graph').classList.toggle('hidden', name !== 'graph');
  $('main').querySelector('.column').classList.toggle('wide', name === 'graph');
  if (name === 'graph') renderGraph();
}

$('view-search').addEventListener('click', () => switchView('search'));
$('view-graph').addEventListener('click', () => switchView('graph'));

function switchTab(name) {
  $('tab-detail').classList.toggle('active', name === 'detail');
  $('tab-chat').classList.toggle('active', name === 'chat');
  $('detail').classList.toggle('hidden', name !== 'detail');
  $('chat').classList.toggle('hidden', name !== 'chat');
}

$('tab-detail').addEventListener('click', () => switchTab('detail'));
$('tab-chat').addEventListener('click', () => { $('panel').classList.add('open'); switchTab('chat'); });

// ── chat (states 5–6) ───────────────────────────────────────────────

function initChatPanel() {
  const chat = $('chat');
  chat.replaceChildren();

  if (!navigator.gpu) {
    state.chat.status = 'unavailable';
    chat.append(el('div', 'no-webgpu',
      'On-device generation requires WebGPU. Retrieval is fully available — ' +
      'use the results to explore the corpus.'));
    setStatus();
    return;
  }

  state.chat.status = 'available';
  setStatus();
  const consent = el('div', 'consent');
  consent.append(el('div', null, 'Chat runs a language model entirely in your browser.'));
  const size = el('div', 'size');
  const extra = config.embed_config ? ` and ${config.embed_config.model_id}` : '';
  size.textContent = `${config.webllm.model}${extra} · large download, cached by your browser`;
  consent.append(size);
  const enable = el('button', 'primary', 'Download and enable');
  enable.addEventListener('click', () => startChat(chat));
  consent.append(enable);
  chat.append(consent);
}

async function startChat(chat) {
  chat.replaceChildren(el('div', 'progress', 'initialising…'));
  state.chat.status = 'loading';
  setStatus();
  // Answers are grounded in the index's rows, so a corpus that has an index loads it first.
  // Without one they are grounded in the nodes the page holds (`groundByWords`).
  let unindexed = '';
  if (config.embed_config) {
    try {
      await loadSemantic((text) => { chat.querySelector('.progress').textContent = text; });
    } catch (e) {
      unindexed = `The corpus index did not load, so nodes are matched to a question by its words: ${e.message ?? e}`;
    }
  }
  try {
    const webllm = await import(config.cdn.webllm);
    const engine = await webllm.CreateMLCEngine(config.webllm.model, {
      initProgressCallback: (p) => {
        chat.querySelector('.progress').textContent = p.text;
      },
    });
    state.chat.engine = engine;
    state.chat.status = 'ready';
  } catch (e) {
    // Weak GPUs: fall back to the smaller model before giving up.
    try {
      const webllm = await import(config.cdn.webllm);
      const engine = await webllm.CreateMLCEngine(config.webllm.fallback_model, {
        initProgressCallback: (p) => {
          chat.querySelector('.progress').textContent = p.text;
        },
      });
      state.chat.engine = engine;
      state.chat.status = 'ready';
    } catch (e2) {
      state.chat.status = 'failed';
      setStatus();
      chat.replaceChildren(el('div', 'no-webgpu', `Model failed to load: ${e2}`));
      return;
    }
  }
  setStatus();

  chat.replaceChildren();
  const thread = el('div');
  thread.id = 'thread';
  if (unindexed) thread.append(el('div', 'note', unindexed));
  const input = el('input');
  input.id = 'chat-input';
  input.placeholder = 'Ask a question about the corpus…';
  chat.append(thread, input);
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && input.value.trim()) {
      const q = input.value.trim();
      input.value = '';
      askQuestion(thread, q);
    }
  });
  input.focus();
}

// How much of the corpus goes in a prompt, in UTF-8 bytes. The models read 4096 tokens, the answer
// included. Bytes and not characters, because a script outside ASCII takes more tokens a letter.
const GROUNDING_BYTES = 8000;

// The nodes a question is answered from when no index is loaded: those that hold most of its
// words first, then the rest, for as long as they fit. A small corpus fits whole, and that is what
// answers "what is this about?", whose words name nothing in it.
function groundByWords(question) {
  const sources = [];
  let room = GROUNDING_BYTES;
  for (const { node } of rankByWords(question)) {
    const facts = (node.properties ?? []).map((p) =>
      `${p.name}: ${typeof p.value === 'object' ? JSON.stringify(p.value) : p.value}`);
    const text = [(node.description ?? '').trim(), facts.join('; ')].filter(Boolean).join('\n');
    const line = new TextEncoder().encode(`- ${node.label} (${node.class}): ${text}`);
    // The best match is cut to fit rather than left out. `stream` drops a letter cut in half.
    if (line.length > room && sources.length) continue;
    sources.push({ path: pathOf(node), label: node.label,
                   line: new TextDecoder().decode(line.subarray(0, room), { stream: true }) });
    room -= Math.min(line.length, room);
  }
  const held = classCounts().map(([cls, count]) => `${count} ${cls}`).join(', ');
  const some = sources.length < state.nodes.size ? ` ${sources.length} of them are below.` : '';
  // Said to be a title, because a small model told "the corpus is X" answers about the letters X.
  const about = `The corpus ${config.domain ? `is titled "${config.domain}" and ` : ''}holds ${state.nodes.size} nodes: ` +
    `${held || 'none'}.${some} What it is about is what its nodes describe.\n\n`;
  return { sources, about };
}

async function askQuestion(thread, question) {
  thread.append(el('div', 'turn user', question));
  const answer = el('div', 'turn assistant', '…');
  thread.append(answer);

  let sources;
  let about = '';
  if (state.index && state.embedder) {
    const qv = await embedQuery(question);
    sources = state.index.rows
      .map((r) => {
        let score = 0;
        for (let i = 0; i < r.vector.length; i++) score += r.vector[i] * qv[i];
        return { ...r, score, line: `- ${r.label}: ${r.text}` };
      })
      .sort((a, b) => b.score - a.score)
      .slice(0, 5);
  } else {
    ({ sources, about } = groundByWords(question));
  }

  const context = sources.map((s) => s.line).join('\n');
  const messages = [
    { role: 'system', content:
      'You answer questions about a specific knowledge corpus. Ground every answer in the ' +
      'provided corpus nodes; if they do not contain the answer, say so plainly.\n\n' +
      `${about}Corpus nodes:\n${context || '(none)'}` },
    { role: 'user', content: question },
  ];

  let text = '';
  const chunks = await state.chat.engine.chat.completions.create({ messages, stream: true });
  for await (const chunk of chunks) {
    text += chunk.choices[0]?.delta?.content ?? '';
    answer.textContent = text;
  }

  if (sources.length) {
    const row = el('div', 'sources');
    for (const s of sources) {
      const chip = el('span', 'source-chip', s.label);
      const id = /corpus\/(.+)\.yml$/.exec(s.path)?.[1];
      if (id) chip.addEventListener('click', () => openDetail(id));
      row.append(chip);
    }
    answer.append(row);
  }
}

boot();
