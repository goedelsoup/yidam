#!/usr/bin/env node
// The style guide, enforced. `docs/style-guide.md` states a sentence ceiling per tier and a
// heading rule; this is what makes them cost something.
//
//   node scripts/check-prose.mjs [--update]
//
// A written standard nobody measures decays in the direction nobody looks — the same failure
// `cli_reference.rs` exists for. Two rules are mechanical enough to check:
//
//   1. Sentence length, per tier. Tier 1 (task pages) 20 words, Tier 2 (reference) 25,
//      Tier 3 (argument, walkthroughs, RFCs) no ceiling — the register is the point there,
//      and `aesthetic-direction.md` commits to it.
//   2. Heading levels may rise only one step at a time. Examples and comments have no
//      bearing on the document outline.
//
// The baseline limits the number of overlong sentences per page. Tighten it as pages improve.
//
// ── the two ways a guard like this rots ──────────────────────────────────────
// A hardcoded roster stops covering new pages without ever going red, so the page set is
// *discovered* and a page missing from the baseline is a failure, not a skip. And a tier
// assignment is a judgement, so an unassigned page fails rather than defaulting to the
// loosest tier — adding a page forces someone to say what it is.

import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
// `--root` and `--baseline` exist so the tests can drive this over a fixture tree. Without
// them the empty-scan guard below is unreachable, and an unreachable guard is one nobody has
// ever seen fire.
const rootArg = process.argv.indexOf('--root');
const baseArg = process.argv.indexOf('--baseline');
const DOCS = rootArg > 0 ? process.argv[rootArg + 1] : join(here, '../../../../docs');
const BASELINE = baseArg > 0 ? process.argv[baseArg + 1] : join(here, 'prose-baseline.json');
// Staged upgrade notes: `.changes/upgrading/`, one note per file until a release files them into
// `upgrading.md`. Only read by default when the real tree is, so a fixture run sees only what
// it was handed.
const notesArg = process.argv.indexOf('--notes');
const NOTES = notesArg > 0 ? process.argv[notesArg + 1]
  : rootArg > 0 ? null : join(here, '../../../../.changes/upgrading');

/** Pages the site does not publish, so the standard does not reach them. */
const UNPUBLISHED = new Set(['README.md']);

/** Tier 1 — task pages. The reader is executing something; ceiling 20. */
export const TIER1 = new Set([
  'index.md', 'guides.md', 'reference.md', 'quickstart.md', 'first-corpus-by-hand.md', 'installation.md', 'configuration.md',
  'connect-an-agent.md', 'troubleshooting.md',
  'editor-setup.md', 'upgrading.md', 'mcp-server.md', 'artifact-vaults.md',
  'sharing-derivations.md', 'cli-reference.md', 'cluster-runs.md', 'source-packs.md',
]);

/** Tier 2 — reference. Descriptive rather than procedural; ceiling 25. */
export const TIER2 = new Set([
  'across-repositories.md', 'trace-a-claim.md', 'agent-walkthrough.md', 'two-agents.md', 'when-agents-disagree.md', 'new-evidence.md', 'anatomy-of-a-tag.md', 'inside-a-proposal.md', 'inside-a-query.md', 'inside-retrieval.md', 'visual-guide.md', 'vocabulary.md', 'information-architecture.md', 'git-branch-model.md', 'bootstrap-flow.md',
  'domain-computer.md', 'web-interface.md', 'sangha-resolution-flow.md',
  'constitutional-governance.md', 'conduct-norms.md', 'quality-rubric.md', 'test-harness.md',
  'post-genesis-measurement.md', 'style-guide.md', 'threat-model.md',
  'ontology/what-an-ontology-is.md', 'ontology/choosing-an-alignment.md',
  'ontology/alignment-in-practice.md',
]);

/** Tier 3 — argument and narrative. No ceiling; the register is deliberate. */
export function isTier3(rel) {
  return rel.startsWith('rfcs/') || rel.startsWith('research/') || rel.startsWith('walkthroughs/')
    || ['what-yidam-is.md', 'aesthetic-direction.md', 'contributing.md', 'versioning.md'].includes(rel);
}

/**
 * The pages `scripts/trim-upgrade-notes.py` moves old releases to. By name and not listed: the
 * script makes one when a release is filed, and it holds text that was Tier 1 on `upgrading.md`.
 */
export const isUpgradeRange = (rel) => /^upgrading-\d+-\d+-to-\d+-\d+\.md$/.test(rel);

export function tierOf(rel) {
  if (TIER1.has(rel) || isUpgradeRange(rel)) return 1;
  if (TIER2.has(rel)) return 2;
  if (isTier3(rel)) return 3;
  return null; // unassigned — a failure, never a default
}

const CEILING = { 1: 20, 2: 25 };

/** Every markdown page under docs/, discovered rather than listed. */
export function pages(root) {
  const out = [];
  for (const entry of readdirSync(root, { withFileTypes: true })) {
    const full = join(root, entry.name);
    if (entry.isDirectory()) out.push(...pages(full).map((p) => join(entry.name, p)));
    else if (entry.name.endsWith('.md')) out.push(entry.name);
  }
  return out;
}

// Keep blank lines so prose blocks stay separate and diagnostics retain source line numbers.
// A shorter fence inside a Markdown example is part of the example. A fence may follow a list
// marker on its line, and its block ends with the list item if nothing closes it first (#3137).
function visibleLines(md) {
  let fence = null;
  let items = [];
  // Where the indented code that five spaces after a marker start is indented to.
  let code = Infinity;
  let comment = false;
  return md.split(/\r?\n/).map((line) => {
    let text = line.trimStart();
    let column = line.length - text.length;
    if (text && !comment) {
      const inside = items.length;
      items = items.filter((item) => column >= item);
      if (items.length < inside) fence = null;
    }
    if (fence) {
      if (column <= fence.deepest && fence.closes.test(text)) fence = null;
      return '';
    }
    if (text && column < code) code = Infinity;
    let deepest = Infinity;
    for (let m; !comment && code === Infinity && (m = /^([-+*]|\d{1,9}[.)])( +|$)/.exec(text)); text = text.slice(m[0].length)) {
      if (m[2].length > 4) code = column + m[1].length + 5;
      column += m[1].length + (code < Infinity || !m[2] ? 1 : m[2].length);
      items.push(column);
      deepest = column + 3;
    }
    const opener = !comment && code === Infinity && text.match(/^(`{3,}(?!.*`)|~{3,})/);
    if (opener) {
      const marker = opener[1];
      fence = { closes: new RegExp(`^${marker[0]}{${marker.length},}\\s*$`), deepest };
      return '';
    }
    if (comment) {
      const end = line.indexOf('-->');
      if (end < 0) return '';
      line = line.slice(end + 3);
      comment = false;
    }
    // A literal comment marker in inline code must not hide the rest of the page.
    line = line.replace(/`[^`]*`/g, (code) => code.replaceAll('<!--', '    '));
    line = line.replace(/<!--.*?-->/g, '');
    const start = line.indexOf('<!--');
    if (start < 0) return line;
    comment = true;
    return line.slice(0, start);
  });
}

function headingSkip(lines) {
  let level = 1;
  for (const [index, line] of lines.entries()) {
    const heading = line.match(/^ {0,3}(#{1,6})(?:\s|$)/);
    if (!heading) continue;
    const next = heading[1].length;
    if (next > level + 1) return index + 1;
    level = next;
  }
  return null;
}

/**
 * Prose paragraphs, and each list item as its own paragraph.
 *
 * Code fences, tables, headings and block quotes are excluded. **List items are not**, and the
 * reason the first version excluded them does not survive contact: joining *adjacent* bullets
 * into one block is what reported 155 run-ons that did not exist, and the fix for that is to
 * start a new block at every marker — not to stop reading bullets. A bullet on a task page is
 * an instruction, and "one instruction per sentence" is the rule it is most likely to break.
 *
 * Excluding them also only ever half-worked. The marker line was skipped and a wrapped item's
 * continuation lines were not, so a two-line bullet was measured from its second line: one
 * finding on `cli-reference` read `record says \`redistributable: true\`.** A default of…`,
 * which is not a sentence anybody wrote. Reading the whole item costs 13 findings across
 * `docs/` and adds 189 sentences, and closes the dodge of bulleting past the ceiling.
 */
export function proseBlocks(md) {
  return blocksFromLines(visibleLines(md));
}

function blocksFromLines(lines) {
  const blocks = [];
  let cur = [];
  const flush = () => { if (cur.length) { blocks.push(cur.join(' ')); cur = []; } };
  for (const line of lines) {
    const s = line.trim();
    const marker = line.match(/^\s*([-*+]\s|\d+\.\s)/);
    if (marker) { flush(); cur.push(s.slice(marker[1].length)); continue; }
    if (!s || /^[|>#]/.test(s) || /^[-*_]{3,}$/.test(s) || /^ {4}/.test(line)) { flush(); continue; }
    cur.push(s);
  }
  flush();
  return blocks;
}

/**
 * Split a paragraph into sentences.
 *
 * The lookahead admits `[`, `` ` `` and `*` as well as a capital: a sentence beginning with a
 * markdown link or inline code is still a sentence, and omitting them silently glued pairs
 * together and inflated every count on the page.
 *
 * The lookbehind lets closing emphasis sit between the full stop and the space, because the
 * house style opens a paragraph with a bold claim — `**One instruction per sentence.** A step
 * that does two things is two sentences.` Without it those are one 27-word sentence, and the
 * page is charged for a run-on it does not contain: 22 of the 146 findings on `cli-reference`
 * and `mcp-server` were this, and every one would have been "fixed" by rewriting prose that
 * was already inside the ceiling.
 */
export function sentences(block) {
  return block.split(/(?<=[.!?][*`_"')\]]*)\s+(?=[A-Z"'*`[(—])/).map((s) => s.trim()).filter(Boolean);
}

/** Words, with inline code and link targets reduced to the token a reader actually reads. */
export function wordCount(s) {
  return s.replace(/`[^`]*`/g, 'C')
    .replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/[*_]+/g, '')
    .split(/\s+/).filter((w) => /\w/.test(w)).length;
}

/**
 * Staged upgrade notes, each held to the Tier 1 ceiling with **no** allowance.
 *
 * A note becomes part of `upgrading.md` when its release is filed, and that page's baseline
 * permits no regression. Measured only after filing, a long sentence would fail the person
 * cutting the release rather than the pull request that wrote it. Zero rather than a baseline
 * of its own, because each file is new text: there is no history for a ratchet to hold.
 */
export function notesOverCeiling(dir) {
  let names;
  try { names = readdirSync(dir); } catch { return []; }
  return names.filter((n) => n.endsWith('.md') && n !== 'README.md').sort()
    .map((n) => ({ name: n, over: measure(readFileSync(join(dir, n), 'utf8'), CEILING[1]).over }))
    .filter((n) => n.over > 0);
}

/** Over-ceiling sentence count, and the first line that skips a heading level. */
export function measure(md, ceiling) {
  let over = 0, total = 0;
  const lines = visibleLines(md);
  for (const b of blocksFromLines(lines)) {
    for (const s of sentences(b)) {
      const n = wordCount(s);
      if (n < 3) continue;
      total++;
      if (ceiling && n > ceiling) over++;
    }
  }
  const skipLine = headingSkip(lines);
  return { over, total, skipsLevel: skipLine !== null, skipLine };
}

// ── run ──────────────────────────────────────────────────────────────────────
// Only when this file *is* the command. The tests import the functions above, and a module
// that gates the real `docs/` as a side effect of being imported would take the whole suite
// down with it the first time a page regressed.
const isEntry = process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1];
if (!isEntry) { /* imported for its exports */ } else {

const update = process.argv.includes('--update');
const found = pages(DOCS).filter((p) => !UNPUBLISHED.has(p)).sort();

if (found.length === 0) {
  console.error(`check-prose: no pages under ${relative(process.cwd(), DOCS)} — the scan found nothing to check.`);
  process.exit(1);
}

let baseline = {};
try {
  baseline = JSON.parse(readFileSync(BASELINE, 'utf8'));
} catch (error) {
  if (error.code !== 'ENOENT') throw error;
}

const untiered = [], regressed = [], beat = [], skipped = [], unlisted = [];
const next = {};

for (const rel of found) {
  const tier = tierOf(rel);
  if (tier === null) { untiered.push(rel); continue; }
  const md = readFileSync(join(DOCS, rel), 'utf8');
  const { over, total, skipLine } = measure(md, CEILING[tier]);
  if (skipLine) skipped.push(`${rel}:${skipLine}`);
  if (tier === 3) continue; // no ceiling; the heading rule still applied above
  next[rel] = over;
  if (!(rel in baseline)) { unlisted.push(`${rel} (${over} over, ${total} sentences)`); continue; }
  if (over > baseline[rel]) regressed.push(`${rel}: ${over} over ceiling, baseline allows ${baseline[rel]}`);
  else if (over < baseline[rel]) beat.push(`${rel}: ${over} — lower its baseline from ${baseline[rel]}`);
}

const problems = [];
if (untiered.length) {
  problems.push(`${untiered.length} page(s) have no tier in check-prose.mjs:\n` +
    untiered.map((p) => `  ${p}`).join('\n') +
    `\nAdd each to TIER1, TIER2 or isTier3 — which tier a page is in is a judgement, not a default.`);
}
if (!update && unlisted.length) {
  problems.push(`${unlisted.length} page(s) are not in prose-baseline.json:\n` +
    unlisted.map((p) => `  ${p}`).join('\n') +
    `\nRun \`node scripts/check-prose.mjs --update\` and commit the baseline.`);
}
if (regressed.length) {
  problems.push(`${regressed.length} page(s) got longer-winded:\n` +
    regressed.map((p) => `  ${p}`).join('\n') +
    `\nSplit the new long sentences, or say why the ceiling does not serve this page.`);
}
if (skipped.length) {
  problems.push(`${skipped.length} page(s) skip a heading level:\n` +
    skipped.map((p) => `  ${p}`).join('\n') +
    `\nNest headings one level at a time. See docs/style-guide.md.`);
}

const longNotes = NOTES ? notesOverCeiling(NOTES) : [];
if (longNotes.length) {
  problems.push(`${longNotes.length} staged upgrade note(s) run past the Tier 1 ceiling of ${CEILING[1]} words:\n` +
    longNotes.map((n) => `  ${n.name}: ${n.over} sentence(s)`).join('\n') +
    `\nThey will be filed into upgrading.md, whose baseline allows no regression. Split them now.`);
}

if (problems.length) {
  console.error(`check-prose: ${problems.length} problem(s).\n\n${problems.join('\n\n')}`);
  process.exit(1);
}

if (update) {
  writeFileSync(BASELINE, `${JSON.stringify(next, null, 2)}\n`);
  console.error(`check-prose: baseline written for ${Object.keys(next).length} page(s).`);
  process.exit(0);
}

const t1 = found.filter((p) => tierOf(p) === 1);
const overT1 = t1.reduce((a, p) => a + next[p], 0);
console.error(`check-prose: ${found.length} page(s) checked, no regressions. ` +
  `Tier 1 carries ${overT1} sentence(s) over its ${CEILING[1]}-word ceiling.` +
  (beat.length ? `\n${beat.length} page(s) beat their baseline:\n${beat.map((b) => `  ${b}`).join('\n')}` : ''));

}
