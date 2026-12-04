// Build the claude.ai Design System artifact's `project/` tree from yidam/design (#520).
//
// The direction of the sync: yidam/design is the only source, and the artifact is output. This
// script writes the tree; it does not publish it. Publishing goes through the claude.ai
// artifact tools (from Claude Code: `publish_files`, mode "patch", `project/design-system.json`
// last), because nothing here holds a claude.ai credential. The steps are in
// yidam/design/readme.md under "Re-syncing the artifact".
//
// usage: node scripts/design-sync.mjs <out-dir> [--index <live design-system.json>]
//
// --index is the artifact's current index, read from the artifact. Its keys are kept (the logo
// asset records point at blobs already uploaded) and only `lastChange` is rewritten. Without
// it a fresh index is written with no logo group, and the run says so.
//
// Run it as `mise run design-sync <out-dir>`: the task pins esbuild, which no workspace here
// depends on. The smoke render takes react and react-dom from yidam/editors/web (`npm ci`).
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const SRC = path.join(REPO, 'yidam/design');
const WEB = path.join(REPO, 'yidam/editors/web');
const args = process.argv.slice(2);
const at = args.indexOf('--index');
const INDEX = at >= 0 ? args.splice(at, 2)[1] : null;
const OUT = args[0] && path.resolve(args[0]);
if (!OUT || OUT === REPO || OUT.startsWith(SRC)) {
  console.error('usage: node scripts/design-sync.mjs <out-dir> [--index <live design-system.json>]\n(the out-dir is emptied first, so it may not be the repository or yidam/design)');
  process.exit(2);
}
const ESBUILD = 'esbuild';
try { execFileSync(ESBUILD, ['--version']); } catch { console.error('no esbuild on PATH: run this as `mise run design-sync <out-dir>`, which pins it'); process.exit(2); }
if (!fs.existsSync(path.join(WEB, 'node_modules/react-dom'))) { console.error('no react-dom in yidam/editors/web: run `npm ci` there'); process.exit(2); }
const SHA = execFileSync('git', ['-C', REPO, 'rev-parse', '--short=8', 'HEAD'], { encoding: 'utf8' }).trim();
if (execFileSync('git', ['-C', REPO, 'status', '--porcelain', '--', 'yidam/design'], { encoding: 'utf8' }).trim()) {
  console.error(`warning: yidam/design has uncommitted changes; meta.source will say ${SHA} but the tree is not that commit`);
}
const P = (...p) => path.join(OUT, 'project', ...p);
const write = (rel, s) => { fs.mkdirSync(path.dirname(P(rel)), { recursive: true }); fs.writeFileSync(P(rel), s); };
const read = (rel) => fs.readFileSync(path.join(SRC, rel), 'utf8');
fs.rmSync(OUT, { recursive: true, force: true });

// ── CSS parsing ──────────────────────────────────────────────────────────
const stripComments = (s) => s.replace(/\/\*[\s\S]*?\*\//g, '');
function blocks(css) {
  // top-level blocks: {selector, body, media}
  const out = []; let i = 0; css = stripComments(css);
  while (i < css.length) {
    const open = css.indexOf('{', i); if (open < 0) break;
    const sel = css.slice(i, open).trim();
    let depth = 1, j = open + 1;
    while (depth && j < css.length) { if (css[j] === '{') depth++; else if (css[j] === '}') depth--; j++; }
    const body = css.slice(open + 1, j - 1);
    if (sel.startsWith('@media')) for (const b of blocks(body)) out.push({ ...b, media: sel });
    else out.push({ selector: sel, body });
    i = j;
  }
  return out;
}
function decls(body) {
  const m = new Map();
  for (const d of body.split(';')) {
    const k = d.indexOf(':'); if (k < 0) continue;
    const name = d.slice(0, k).trim(); if (!name.startsWith('--')) continue;
    m.set(name.slice(2), d.slice(k + 1).replace(/\s+/g, ' ').trim());
  }
  return m;
}
// comments preceding a declaration, used as usage notes
function notes(css) {
  const m = new Map();
  const re = /--([\w-]+)\s*:[^;]*;[ \t]*\/\*\s*([^*]*?)\s*\*\//g; let x;
  while ((x = re.exec(css))) if (!x[2].startsWith('@kind')) m.set(x[1], x[2]);
  return m;
}

const tokenFiles = read('tokens.css').split('\n')
  .map((l) => l.trim().match(/^@import "\.\/(.+)";$/)?.[1]).filter(Boolean)
  .filter((f) => f.startsWith('tokens/') && f !== 'tokens/fonts.css');
const root = new Map(), themes = { tara: new Map(), kal: new Map(), manny: new Map(), dark: new Map() };
const note = new Map(); const order = []; const fileOf = new Map();
for (const f of tokenFiles) {
  const css = read(f);
  for (const [k, v] of notes(css)) note.set(k, v);
  for (const b of blocks(css)) {
    if (b.media && b.media.includes('reduced-motion')) continue;
    if (b.media) continue; // the prefers-color-scheme copy of [data-theme="dark"]; the gate keeps them equal
    const t = b.selector.match(/^\[data-theme="(\w+)"\]$/)?.[1];
    const target = b.selector === ':root' ? root : t ? themes[t] : null;
    if (!target) continue;
    for (const [k, v] of decls(b.body)) {
      if (target === root && !root.has(k)) { order.push(k); fileOf.set(k, f); }
      target.set(k, v);
    }
  }
}

// ── tokens.json ─────────────────────────────────────────────────────────
const isColor = (v) => /^(#|rgba?\(|hsla?\(|oklch\(|var\(--|transparent$)/.test(v);
const caveats = [];
function colorValue(v, name) {
  const a = v.match(/^var\(--([\w-]+)\)$/); if (a) return `{${a[1]}}`;
  if (v === 'transparent') { caveats.push(name); return 'rgba(0, 0, 0, 0)'; }
  return v;
}
const FAMILY_NOTE = {
  ink: 'Ink, the warm neutral scale and the ground of all surfaces.',
  gold: 'Gold, the primary accent: deliberate, precious, earned.',
  rigpa: 'Rigpa, the blue of settled understanding.',
  ma: 'Ma, the dusty rose of individual voice and inquiry.',
  jade: 'Jade, the tara theme accent.',
  crimson: 'Crimson, the kal theme accent.',
  saffron: 'Saffron, the manny theme accent.',
  vermilion: 'Vermilion, destruction. Not a theme accent; never re-declared per theme.',
};
function usage(name) {
  if (note.has(name)) return note.get(name);
  const fam = name.match(/^(ink|gold|rigpa|ma|jade|crimson|saffron|vermilion)-(\d+)$/);
  if (fam) return `${FAMILY_NOTE[fam[1]]} Step ${fam[2]}. Primitive: reach for a semantic role first.`;
  const claim = name.match(/^(verified|inference|open)-(bg|fg|border)(-dark)?$/);
  if (claim) return `Claim state ${claim[1]}, ${claim[2]}${claim[3] ? ', dark ground' : ''}. Epistemic honesty in colour; read through --status-${claim[1]}-${claim[2]}.`;
  const role = name.split('-')[0];
  const R = {
    surface: 'Surface role.', text: 'Text role.', border: 'Border role.', action: 'Interactive control role; follows the theme accent.',
    status: 'Claim status role: verified, inference or open. Not a run outcome.', danger: 'Destructive action or invalid field. Declared once; no theme restyles it.',
    run: 'Run outcome (tests, measurements). Deliberately not the claim triple.', phase: 'Phase tint; follows the theme accent.',
    tone: 'A brand hue for a chip, tag or avatar; not themed.',
  };
  return `${R[role] ?? ''} ${name.replace(/-/g, ' ')}.`.trim();
}

const colorTokens = []; const families = {};
const push = (fam, t) => (families[fam] ??= { tokens: [] }).tokens.push(t);
const seen = new Set();
for (const name of order) {
  const v = root.get(name);
  if (seen.has(name)) continue; seen.add(name);
  if (isColor(v)) {
    const value = { sid: colorValue(v, name) };
    for (const [t, m] of Object.entries(themes)) if (m.has(name)) value[t] = colorValue(m.get(name), name);
    colorTokens.push({ name, value, usage: usage(name) });
    continue;
  }
  const f = fileOf.get(name);
  if (name.startsWith('space-inset') || name.startsWith('transition-') || name.startsWith('font-') || name.startsWith('text-')) continue;
  if (f.endsWith('spacing.css')) push('spacing', { name, value: v, usage: usage(name) });
  else if (name.startsWith('radius-')) push('radius', { name, value: v, usage: usage(name) });
  else if (name.startsWith('border-')) push('borderWidth', { name, value: v, usage: usage(name) });
  else if (name.startsWith('shadow-')) push('shadow', { name, value: v, usage: usage(name) });
  else if (name.startsWith('duration-')) push('duration', { name, value: v, usage: usage(name) });
  else if (name.startsWith('ease-')) push('easing', { name, value: v, usage: usage(name) });
  else if (name.startsWith('leading-')) push('leading', { name, value: v, usage: usage(name) });
  else if (name.startsWith('weight-')) push('weight', { name, value: v, usage: usage(name) });
  else if (name.startsWith('tracking-')) push('tracking', { name, value: v, usage: usage(name) });
  else throw new Error(`unplaced token ${name}=${v}`);
}
// every themed name must exist at :root
for (const [t, m] of Object.entries(themes)) for (const k of m.keys()) if (!root.has(k)) throw new Error(`${t} overrides ${k}, absent at :root`);
for (const c of caveats) { const t = colorTokens.find((x) => x.name === c); t.usage += ' Source value is `transparent`, written here as rgba(0, 0, 0, 0).'; }

// fonts
const fontsCss = read('tokens/fonts.css');
const fonts = [];
for (const b of blocks(fontsCss)) {
  if (b.selector !== '@font-face') continue;
  const g = (k) => b.body.match(new RegExp(`${k}\\s*:\\s*([^;]+);`))?.[1].trim();
  const src = g('src').match(/url\('([^']+)'\)/)[1];
  const file = `fonts/${path.basename(src)}`;
  fs.mkdirSync(P('fonts'), { recursive: true });
  fs.copyFileSync(path.join(SRC, 'tokens', src), P(file));
  fonts.push({ family: g('font-family').replace(/'/g, ''), file, weight: g('font-weight'), style: g('font-style'), unicodeRange: g('unicode-range') });
}
for (const fam of fs.readdirSync(path.join(SRC, 'tokens/fonts'))) {
  const lic = path.join(SRC, 'tokens/fonts', fam, 'LICENSE');
  if (fs.existsSync(lic)) write(`licenses/${fam}-OFL.txt`, fs.readFileSync(lic, 'utf8'));
}
const typo = read('tokens/typography.css'); const td = decls(blocks(typo)[0].body);
const px = (rem) => `${parseFloat(rem) * 16}px`;
const sizes = [...td].filter(([k]) => k.startsWith('text-'));
const type = {
  fonts,
  families: { display: td.get('font-display'), serif: td.get('font-serif'), ui: td.get('font-ui'), mono: td.get('font-mono') },
  groups: [
    { name: 'Display', family: 'display', styles: sizes.filter(([k]) => /^text-(2xl|3xl|4xl|5xl|6xl|7xl)$/.test(k)).reverse().map(([k, v]) => ({ name: `display-${k.slice(5)}`, fontSize: px(v), lineHeight: td.get('leading-tight'), fontWeight: 400 })) },
    { name: 'Prose', family: 'serif', styles: ['lg', 'base', 'sm'].map((s) => ({ name: `prose-${s}`, fontSize: px(td.get(`text-${s}`)), lineHeight: td.get('leading-relaxed'), fontWeight: 400 })) },
    { name: 'UI', family: 'ui', styles: ['base', 'sm', 'xs', '2xs'].map((s) => ({ name: `ui-${s}`, fontSize: px(td.get(`text-${s}`)), lineHeight: td.get('leading-normal'), fontWeight: s === 'base' ? 400 : 500 })) },
    { name: 'Mono', family: 'mono', styles: ['sm', 'xs'].map((s) => ({ name: `mono-${s}`, fontSize: px(td.get(`text-${s}`)), lineHeight: td.get('leading-normal'), fontWeight: 400 })) },
  ],
};

// ── components ──────────────────────────────────────────────────────────
const barrel = read('index.js');
const comps = [...barrel.matchAll(/export \{ (\w+) \} from '\.\/components\/(\w+)\/\w+\.jsx';/g)].map((m) => ({ name: m[1], group: m[2] }));
const GROUP = { core: 'Core', feedback: 'Feedback', forms: 'Forms', knowledge: 'Knowledge', measurement: 'Measurement', navigation: 'Navigation' };

const tokens = {
  name: 'yidam', version: 1,
  meta: {
    source: 'github', repo: 'goedelsoup/yidam', ref: `main@${SHA}`, package: 'yidam/design',
    paths: { tokens: 'yidam/design/tokens.css', readme: 'yidam/design/readme.md', assets: 'yidam/design/assets', components: 'yidam/design/index.js' },
    components: Object.fromEntries(comps.map((c) => [c.name, `yidam/design/components/${c.group}/${c.name}.jsx`])),
    synced: new Date().toISOString().slice(0, 10),
    notSynced: '--space-inset-* and --transition-* are composites (two lengths; property lists) the token grammar has no family for: they ship in components/bundle.css. --text-* sizes are expressed as type styles. The prefers-color-scheme block equals [data-theme="dark"] and is the dark theme here.',
  },
  color: {
    themes: [{ id: 'sid', name: 'sid (gold, default)' }, { id: 'tara', name: 'tara (jade)' }, { id: 'kal', name: 'kal (crimson)' }, { id: 'manny', name: 'manny (saffron)' }, { id: 'dark', name: 'dark' }],
    tokens: colorTokens,
  },
  type,
  ...families,
};
// name uniqueness across non-type families
const all = [...colorTokens, ...Object.values(families).flatMap((f) => f.tokens)].map((t) => t.name);
const dup = all.filter((n, i) => all.indexOf(n) !== i); if (dup.length) throw new Error(`duplicate token names ${dup}`);
if (Object.keys(families).length + 1 > 12) throw new Error('too many families');
write('tokens.json', JSON.stringify(tokens, null, 2) + '\n');

// bundle
const entry = path.join(OUT, 'entry.jsx');
fs.writeFileSync(entry, comps.map((c) => `export { ${c.name} } from ${JSON.stringify(path.join(SRC, 'components', c.group, c.name + '.jsx'))};`).join('\n'));
const shim = path.join(OUT, 'react-shim.js');
fs.writeFileSync(shim, `const R = window.React; export default R; export const { useState, useEffect, useId, useRef, useMemo, useCallback, Fragment, createElement } = R;`);
const built = execFileSync(ESBUILD, [entry, '--bundle', '--format=iife', '--global-name=Yidam', '--minify', '--jsx=transform', '--jsx-factory=React.createElement', '--jsx-fragment=React.Fragment', `--alias:react=${shim}`, '--define:process.env.NODE_ENV="production"', '--inject:' + shim, '--legal-comments=none'], { encoding: 'utf8' });
fs.rmSync(entry); fs.rmSync(shim);
const bundle = `/* @ds-bundle: ${JSON.stringify({ format: 4, namespace: 'Yidam', components: comps.map((c) => c.name) })} */\n${built.replace(/var Yidam\s*=/, 'window.Yidam=')}`;
if (/<\/script|<!--/i.test(bundle)) throw new Error('bundle holds </script or <!--');
write('components/bundle.js', bundle);

const motion = read('tokens/motion.css'); const md = decls(blocks(motion)[0].body);
const sp = decls(blocks(read('tokens/spacing.css'))[0].body);
write('components/bundle.css', `/* Composites the token grammar has no family for, copied from yidam/design/tokens @ ${SHA}. */
:root {
${[...sp].filter(([k]) => k.startsWith('space-inset')).map(([k, v]) => `  --${k}: ${v};`).join('\n')}
${[...md].filter(([k]) => k.startsWith('transition-')).map(([k, v]) => `  --${k}: ${v};`).join('\n')}
}
@media (prefers-reduced-motion: reduce) {
  :root { ${[...md].filter(([k]) => k.startsWith('duration-')).map(([k]) => `--${k}: 0ms;`).join(' ')} }
}
body { font-family: var(--font-ui); color: var(--text-primary); background: var(--surface-base); }
`);
write('components/index.d.ts', comps.map((c) => `// ── ${c.name} (${c.group}) ──\n` + read(`components/${c.group}/${c.name}.d.ts`).trim()).join('\n\n') + '\n');

// previews: the .prompt.md examples with their free variables made literal
const PREVIEW = {
  Avatar: [72, `<Row><Avatar name="alice" variant="human" size="md" /><Avatar name="agent-01" variant="agent" size="sm" /><Avatar name="ma/bob" size="lg" /></Row>`],
  Badge: [72, `<Row><Badge variant="gold">genesis</Badge><Badge variant="rigpa" dot>rigpa/first-synthesis</Badge><Badge variant="verified">verified</Badge><Badge variant="open" size="sm">open question</Badge></Row>`],
  Button: [80, `<Row><Button variant="primary" size="md">Commit epistemic</Button><Button variant="ghost" size="sm">Discard</Button><Button variant="subtle" size="sm">Details</Button><Button variant="danger" size="md">Delete node</Button></Row>`],
  Card: [150, `<Row><Card padding="md"><p style={{margin:0}}>Node content goes here.</p></Card><Card padding="sm" onClick={() => {}}><strong>Watershed Boundaries</strong></Card></Row>`],
  Tag: [72, `<Row><Tag onRemove={() => {}}>watershed</Tag><Tag variant="rigpa" onRemove={() => {}}>rigpa/first-synthesis</Tag><Tag variant="gold">axiom</Tag></Row>`],
  Dialog: [420, `<Dialog open onClose={() => {}} title="Commit epistemic change" footer={<><Button variant="ghost">Cancel</Button><Button>Commit</Button></>}><Textarea label="Commit message" rows={4} placeholder="What changed in the world of knowledge?" /></Dialog>`],
  Toast: [260, `<Col><Toast type="success" message="Epistemic commit recorded" detail="3 nodes updated · genesis@a3f2b1c" onDismiss={() => {}} /><Toast type="info" message="Index refresh in progress" /><Toast type="error" message="Connector failed" detail="nwis: upstream timeout" onDismiss={() => {}} /></Col>`],
  Checkbox: [96, `<Col><Checkbox label="Commit as epistemic event" checked onChange={() => {}} /><Checkbox label="Include generated nodes" checked={false} disabled /></Col>`],
  Input: [260, `<Col><Input label="Node title" placeholder="e.g. watershed-boundaries" /><Input label="Commit hash" error="Must be a valid 7-char hash" value="a3f2" onChange={() => {}} /></Col>`],
  Radio: [96, `<Col><Radio name="phase" value="Investigation" label="Investigation" checked onChange={() => {}} /><Radio name="phase" value="Synthesis" label="Synthesis" checked={false} onChange={() => {}} /></Col>`],
  Select: [120, `<Select label="Phase type" value="Synthesis" onChange={() => {}} options={['Investigation', 'Extraction', 'Synthesis', 'Assessment']} />`],
  Switch: [96, `<Col><Switch label="Include generated nodes" checked onChange={() => {}} /><Switch label="Strict mode" checked={false} disabled /></Col>`],
  Textarea: [180, `<Textarea label="Node excerpt" helper="2–10 sentences; one concept only" rows={4} />`],
  BranchRef: [72, `<Row><BranchRef branch="ma/alice" /><BranchRef branch="rigpa/first-synthesis" /><BranchRef branch="ma/alice" commit="3d8f2a1" /><BranchRef branch="ma/agent-01" short /></Row>`],
  ClaimMarker: [140, `<p style={{fontFamily:'var(--font-serif)', fontSize:'var(--text-base)', lineHeight:1.6, margin:0, maxWidth:560}}>Base flow in the watershed <ClaimMarker type="verified" /> is between 0.3 and 1.2 m³/s. Peak flows <ClaimMarker type="inference" annotation="based on NWIS gauge 09380000" /> occur in spring. Whether snowmelt drives peak timing <ClaimMarker type="open" /> remains under investigation.</p>`],
  NodeCard: [420, `<Col><NodeCard path=".yidam/corpus/hydrology/watershed-boundaries.md" title="Watershed Boundaries" excerpt="The study watershed is bounded by the Continental Divide to the north and the state line to the south, encompassing 2,400 km²." outgoing={4} incoming={7} lineCount={18} lastModified="2 days ago" markers={['verified']} onClick={() => {}} /><NodeCard path=".yidam/corpus/hydrology/?" title="What drives sediment transport seasonality?" markers={['open']} outgoing={2} incoming={1} isOpenQuestion /></Col>`],
  PhaseTag: [72, `<Row><PhaseTag phase="Investigation" /><PhaseTag phase="Extraction" /><PhaseTag phase="Synthesis" /><PhaseTag phase="Assessment" /></Row>`],
  CoverageBar: [180, `<Col><CoverageBar label="This change" covered={41} uncovered={7} unmeasured={0} features={['reports']} /><CoverageBar label="This change" covered={0} uncovered={0} unmeasured={128} features={['reports']} /></Col>`],
  Sparkline: [140, `<Col><Sparkline label="Tests asserting" points={[1381, 1394, 1401]} /><Sparkline label="Test seconds" points={[68.2, 71.0, 74.9]} higherIsWorse format={(v) => v.toFixed(1) + 's'} /></Col>`],
  StatusMeter: [180, `<Col><StatusMeter label="ci (cli)" asserted={1397} failed={0} skipped={23} /><StatusMeter label="yidam::vault_s3" asserted={0} failed={0} skipped={2} /></Col>`],
  Breadcrumb: [96, `<Col><Breadcrumb items={[{ label: 'corpus', href: '#' }, { label: 'hydrology' }, { label: 'watershed-boundaries.md' }]} mono /><Breadcrumb items={[{ label: 'Home', href: '#' }, { label: 'Graph', href: '#' }, { label: 'Node detail' }]} /></Col>`],
  Tabs: [120, `<Col><Tabs tabs={TABS} activeTab="corpus" onChange={() => {}} /><Tabs tabs={TABS} activeTab="catalog" onChange={() => {}} variant="pill" size="sm" /></Col>`],
  Tooltip: [120, `<Row><Tooltip content="Outgoing edges represent directional knowledge links"><button>→ 4</button></Tooltip><Tooltip content="ma/alice@3d8f2a1" position="right" delay={200}><Avatar name="alice" size="xs" /></Tooltip></Row>`],
};
const missing = comps.filter((c) => !PREVIEW[c.name]); if (missing.length) throw new Error(`no preview for ${missing.map((c) => c.name)}`);
const tf = (src) => execFileSync(ESBUILD, ['--loader=jsx', '--jsx=transform', '--jsx-factory=React.createElement', '--jsx-fragment=React.Fragment', '--minify-whitespace'], { input: src, encoding: 'utf8' });
for (const c of comps) {
  const [h, jsx] = PREVIEW[c.name];
  const js = tf(`const { ${comps.map((x) => x.name).join(', ')} } = window.Yidam;
const Row = ({ children }) => <div style={{ display: 'flex', gap: 'var(--space-3)', alignItems: 'center', flexWrap: 'wrap' }}>{children}</div>;
const Col = ({ children }) => <div style={{ display: 'flex', flexDirection: 'column', gap: 'var(--space-3)', maxWidth: 560 }}>{children}</div>;
const TABS = [{ id: 'corpus', label: 'Corpus', count: 24 }, { id: 'catalog', label: 'Catalog', count: 8 }, { id: 'open', label: 'Open questions', count: 3 }];
ReactDOM.createRoot(document.getElementById('root')).render(${jsx});`);
  write(`components/${c.name}/preview.html`, `<!-- @dsCard group="${GROUP[c.group]}" height=${h} -->
<!doctype html>
<html><head><meta charset="utf-8"><style>body{margin:0;padding:var(--space-4);}</style></head>
<body><div id="root"></div>
<script>
${js.trim()}
</script>
</body></html>
`);
  write(`components/${c.name}/README.md`, `# ${c.name}\n\n${read(`components/${c.group}/${c.name}.prompt.md`).trim()}\n\n---\nSource: \`yidam/design/components/${c.group}/${c.name}.jsx\` @ ${SHA}. The consumer provides React 18 and the yidam tokens on an ancestor.\n`);
}

// ── README ──────────────────────────────────────────────────────────────
const readme = read('readme.md');
const section = (h) => { const i = readme.indexOf(`\n${h}\n`); const rest = readme.slice(i + h.length + 2); const j = rest.search(/\n## /); return rest.slice(0, j < 0 ? undefined : j).trim(); };
write('README.md', `# yidam

> What you commit to shapes you.

The design system of yidam and the repositories derived from it: living knowledge artifacts kept by humans and agents in git. This page is generated from \`yidam/design/\` in [goedelsoup/yidam](https://github.com/goedelsoup/yidam) at \`${SHA}\`; the repository is the only source. To change anything here, edit the code and re-sync.

## What yidam is

${section('## What yidam is')}

## Design Philosophy

${section('## Design Philosophy')}

## Content Fundamentals

${section('## Content Fundamentals')}

## Visual Foundations

${section('## Visual Foundations')}

## Iconography

${section('## Iconography')}

## Using the system

- Colours: ask for a semantic role (\`--surface-*\`, \`--text-*\`, \`--action-*\`, \`--status-*\`, \`--run-*\`, \`--phase-*\`, \`--tone-*\`, \`--danger-*\`), never a primitive step. The primitives exist so the roles have something to point at.
- Themes: \`sid\` is the default at \`:root\`; \`tara\`, \`kal\` and \`manny\` restyle the accent only; \`dark\` moves every role to a dark ground. Set \`data-theme\` on \`<html>\` or a subtree.
- Components: \`window.Yidam.<Name>\` here; \`import { Name } from 'yidam/design/index.js'\` in the repository. Each takes React 18 from the consumer and inline styles that read the tokens, so the tokens must be loaded on an ancestor.
- Fonts: Cormorant Garamond (display), Spectral (prose), DM Sans (UI), IBM Plex Mono (paths, refs, hashes). All vendored as woff2 under the SIL Open Font License 1.1; the licences are in \`licenses/\`.

## Not synced

- \`--space-inset-*\` (two lengths each) and \`--transition-*\` (property lists) have no token family; they ship in \`components/bundle.css\`, with the reduced-motion block that sets every duration to 0ms.
- \`--action-ghost-bg\` is \`transparent\` in the source, written as \`rgba(0, 0, 0, 0)\` in the tokens.
- The \`prefers-color-scheme: dark\` block equals \`[data-theme="dark"]\` (a repository gate compares them) and appears here only as the \`dark\` theme.
- \`guidelines/*.card.html\` and \`ui_kits/web-agent/DESIGN.md\` stay in the repository.
`);

// ── cover ───────────────────────────────────────────────────────────────
write('components/Cover/preview.html', `<!-- @dsCard group="Cover" height=360 -->
<!--
  Derived from yidam/design @ ${SHA}: the four primitive families the brand names (ink ground, gold accent,
  rigpa recognition, ma inquiry), Cormorant Garamond for the name, small radii ("precision over softness"),
  and a 1px hairline grid for the commit graph. Restraint over ornamentation: no gradient, no glow.
  Blocks sit right of x=480; every fill is a class bound to a token.
-->
<!doctype html>
<html><head><meta charset="utf-8"><style>
  body { margin: 0; }
  .c { position: relative; width: 100%; height: 360px; background: var(--ink-0); overflow: hidden; font-family: var(--font-ui); }
  .grid { position: absolute; inset: 0; background-image: linear-gradient(var(--ink-100) 1px, rgba(0,0,0,0) 1px), linear-gradient(90deg, var(--ink-100) 1px, rgba(0,0,0,0) 1px); background-size: 24px 24px; opacity: .7; }
  .name { position: absolute; left: 48px; top: 112px; font-family: var(--font-display); font-weight: 300; font-size: 96px; line-height: 1; color: var(--ink-900); letter-spacing: var(--tracking-tight); }
  .tag { position: absolute; left: 52px; top: 228px; font-family: var(--font-serif); font-style: italic; font-size: var(--text-lg); color: var(--ink-600); }
  .ref { position: absolute; left: 52px; bottom: 32px; font-family: var(--font-mono); font-size: var(--text-xs); color: var(--ink-500); letter-spacing: var(--tracking-wide); }
  .b { position: absolute; border-radius: var(--radius-sm); }
  .ink { background: var(--ink-900); } .gold { background: var(--gold-500); } .rigpa { background: var(--rigpa-600); } .ma { background: var(--ma-500); } .gold-l { background: var(--gold-100); }
</style></head>
<body><div class="c">
  <div class="grid"></div>
  <div class="b ink"   style="left:528px; top:48px;  width:144px; height:264px"></div>
  <div class="b gold"  style="left:696px; top:48px;  width:96px;  height:120px"></div>
  <div class="b gold-l" style="left:696px; top:192px; width:96px; height:120px"></div>
  <div class="b rigpa" style="left:816px; top:48px;  width:72px;  height:168px"></div>
  <div class="b ma"    style="left:816px; top:240px; width:72px;  height:72px"></div>
  <div class="name">yidam</div>
  <div class="tag">What you commit to shapes you.</div>
  <div class="ref">goedelsoup/yidam · yidam/design · ${SHA}</div>
</div></body></html>
`);

const counts = { colors: colorTokens.length, families: Object.fromEntries(Object.entries(families).map(([k, v]) => [k, v.tokens.length])), fonts: fonts.length, comps: comps.length };

// ── design-system.json ──────────────────────────────────────────────────
// The artifact type's "Revising" rule: a re-sync keeps every key of the live index and changes
// only what it means to. Here that is `lastChange`; everything else is read back as it was.
const now = new Date().toISOString();
const lastChange = {
  by: 'goedelsoup', at: now, via: `GitHub · goedelsoup/yidam@${SHA}`,
  note: 'Generated from yidam/design (#520); the repository is the only source.',
};
let index;
if (INDEX) {
  index = { ...JSON.parse(fs.readFileSync(INDEX, 'utf8')), lastChange };
} else {
  console.error('warning: no --index, so the index is fresh and has no Logos group; publishing it would drop the logos. Read project/design-system.json from the artifact and pass it.');
  index = {
    v: 3, layout: 'files', createdOnFiles: { v: 1, at: now }, title: 'yidam', namespace: 'Yidam',
    libraries: [{ name: 'react', version: '18' }, { name: 'react-dom', version: '18' }],
    sections: {}, groups: [], assetGroups: {}, blobs: {},
    docs: { readme: 'project/README.md', sections: [] }, editing: 'code', lastChange,
  };
}
write('design-system.json', JSON.stringify(index, null, 2) + '\n');

// ── smoke render ────────────────────────────────────────────────────────
// Every preview runs against the bundle it ships with, server-side, before anything is
// published: a preview that throws here is a blank card in the artifact.
const require = createRequire(path.join(WEB, 'package.json'));
const React = require('react');
const Server = require('react-dom/server');
const failures = [];
{
  const g = globalThis;
  g.window = { React }; g.React = React;
  (0, eval)(fs.readFileSync(P('components/bundle.js'), 'utf8'));
  g.Yidam = g.window.Yidam;
  for (const c of fs.readdirSync(P('components'))) {
    const file = P('components', c, 'preview.html');
    if (c === 'Cover' || !fs.existsSync(file)) continue;
    const js = fs.readFileSync(file, 'utf8').match(/<script>\n([\s\S]*)\n<\/script>/)?.[1];
    let html = '';
    g.document = { getElementById: () => ({}) };
    g.ReactDOM = { createRoot: () => ({ render: (el) => { html = Server.renderToStaticMarkup(el); } }) };
    try { (0, eval)(js); if (!html) throw new Error('rendered nothing'); } catch (e) { failures.push(`${c}: ${e.message}`); }
  }
}
console.log(JSON.stringify({ ...counts, sha: SHA, out: path.join(OUT, 'project') }));
if (failures.length) { console.error('previews that do not render:\n  ' + failures.join('\n  ')); process.exit(1); }
