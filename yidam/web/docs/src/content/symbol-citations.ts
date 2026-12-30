/**
 * A citation of source names a file and a symbol: `[label](../path/file.rs#symbol)` (#2693).
 *
 * The line a symbol is on is true for one commit, so it is not written down. It is resolved
 * here, when the site is built, and the rendered link carries the lines the symbol is on in
 * the tree being built.
 *
 * This is the second of two implementations. The first is the gate,
 * `yidam/cli/tests/gates/line_citations.rs`, which holds every such citation in `docs/` to a
 * symbol that exists, on every change to the repository. Both read one table of cases,
 * `test/symbol-citations.json`, so they cannot disagree about a symbol without a test saying
 * so. Change the rule in both, and add the case to the table.
 *
 * What a symbol is, by the file's extension:
 *
 *   - Rust: an item. `Type::member` is a method, variant or field of `Type`.
 *   - TypeScript and JavaScript: a declaration. `Class.member` is a member.
 *   - Shell: a function.
 *   - TOML: a table, or `table.key`.
 *   - YAML: a key path, `jobs.build.steps`.
 *
 * A name defined more than once means the shallowest definition, and the first of those.
 */

type Lang = 'rust' | 'script' | 'shell' | 'toml' | 'yaml';

/** Lines, 1-based and inclusive. */
export interface Lines {
  start: number;
  end: number;
}

const EXTENSIONS: Record<string, Lang> = {
  rs: 'rust',
  ts: 'script', tsx: 'script', js: 'script', jsx: 'script', mjs: 'script', cjs: 'script',
  sh: 'shell', bash: 'shell',
  toml: 'toml',
  yml: 'yaml', yaml: 'yaml',
};

const RUST_ITEM =
  /^(?:pub(?:\([^)]*\))?\s+)?(?:(?:default|async|const|unsafe|extern(?:\s+"[^"]*")?)\s+)*(fn|struct|enum|union|trait|type|const|static|mod|macro_rules!)\s+(?:mut\s+)?([A-Za-z_][A-Za-z0-9_]*)/;
const RUST_IMPL =
  /^(?:unsafe\s+)?impl\b(?:<.*?>)?\s+(?:.*\s+for\s+)?(?:[A-Za-z_][A-Za-z0-9_]*::)*([A-Za-z_][A-Za-z0-9_]*)/;
const RUST_SCOPES = new Set(['struct', 'enum', 'union', 'trait', 'mod']);
const SCRIPT_ITEM =
  /^(?:export\s+)?(?:default\s+)?(?:declare\s+)?(?:abstract\s+)?(?:async\s+)?(function\*?|class|interface|type|enum|namespace|const|let|var)\s+([A-Za-z_$][A-Za-z0-9_$]*)/;
const SHELL_FN = /^(?:function\s+([A-Za-z_][A-Za-z0-9_-]*)|([A-Za-z_][A-Za-z0-9_-]*)\s*\(\))/;

const MEMBER_MODIFIERS = new Set([
  'pub', 'public', 'private', 'protected', 'static', 'async', 'readonly', 'get', 'set',
  'declare', 'abstract', 'override',
]);

/** The language a symbol in `path` is read in, or `undefined` when none can be named there. */
export function languageOf(path: string): Lang | undefined {
  const ext = path.slice(path.lastIndexOf('.') + 1);
  return Object.hasOwn(EXTENSIONS, ext) ? EXTENSIONS[ext] : undefined;
}

const indent = (line: string) => line.length - line.trimStart().length;

/** The name a line declares, and whether the declaration can hold members. */
function declared(lang: Lang, trimmed: string): { name: string; scope: boolean } | undefined {
  if (lang === 'rust') {
    const m = RUST_ITEM.exec(trimmed);
    return m ? { name: m[2], scope: RUST_SCOPES.has(m[1]) } : undefined;
  }
  if (lang === 'script') {
    const m = SCRIPT_ITEM.exec(trimmed);
    return m ? { name: m[2], scope: true } : undefined;
  }
  if (lang === 'shell') {
    const m = SHELL_FN.exec(trimmed);
    return m ? { name: m[1] ?? m[2], scope: false } : undefined;
  }
  return undefined;
}

/** Whether a line inside a scope is the member `name`: a variant, a field or a method. */
function isMember(trimmed: string, name: string): boolean {
  let rest = trimmed;
  for (;;) {
    if (rest.startsWith('pub(')) {
      const close = rest.indexOf(')');
      if (close === -1) return false;
      rest = rest.slice(close + 1).trimStart();
      continue;
    }
    const word = /^[A-Za-z0-9_$]*/.exec(rest)![0];
    const after = rest.slice(word.length);
    if (MEMBER_MODIFIERS.has(word) && after.startsWith(' ') && word !== name) {
      rest = after.trimStart();
      continue;
    }
    return word === name;
  }
}

/** The last line of the item that opens on line `i`, both 0-based. */
function extent(lines: string[], i: number): number {
  const at = indent(lines[i]);
  const t = lines[i].trim();
  if (t.endsWith(';') || t.endsWith('}') || t.endsWith(',')) return i;
  let last = i;
  for (let j = i + 1; j < lines.length; j++) {
    const tt = lines[j].trim();
    if (tt === '') continue;
    const ind = indent(lines[j]);
    if (ind > at) {
      last = j;
      continue;
    }
    if (ind < at) break;
    const first = tt[0];
    if (first === '}' || first === ')' || first === ']') {
      last = j;
      if (tt.endsWith('{') || tt.endsWith('(') || tt.endsWith('[')) continue;
      break;
    }
    if (first === '{' || tt.startsWith('where')) {
      last = j;
      continue;
    }
    break;
  }
  return last;
}

const LEADS: Record<Lang, string[]> = {
  rust: ['//', '#['],
  script: ['//', '/*', '*', '@'],
  shell: ['#'],
  toml: ['#'],
  yaml: ['#'],
};

/** The first line of the comments and attributes written directly above line `i`, or `i`. */
function lead(lang: Lang, lines: string[], i: number): number {
  let at = i;
  while (at > 0) {
    const t = lines[at - 1].trim();
    if (!LEADS[lang].some((m) => t.startsWith(m)) || t.startsWith('#!')) break;
    at -= 1;
  }
  return at;
}

/** The shallowest of `found`, and the first of those. */
function shallowest(lines: string[], found: number[]): number | undefined {
  let best: number | undefined;
  for (const i of found) {
    if (best === undefined || indent(lines[i]) < indent(lines[best])) best = i;
  }
  return best;
}

function resolveCode(lang: Lang, path: string, lines: string[], symbol: string): [number, number] | undefined {
  let segments = lang === 'shell' ? [symbol] : symbol.split(lang === 'rust' ? '::' : '.');
  if (lang === 'rust') {
    // `crate::`, and the file's own module name, say where the file is and name nothing in it.
    const parts = path.split('/');
    const stem = parts[parts.length - 1].replace(/\.[^.]*$/, '');
    const module = ['mod', 'lib', 'main'].includes(stem) ? (parts[parts.length - 2] ?? stem) : stem;
    while (segments.length > 1 && (['crate', 'self', 'super'].includes(segments[0]) || segments[0] === module)) {
      segments = segments.slice(1);
    }
  }
  if (segments.some((s) => s === '') || lines.length === 0) return undefined;
  let ranges: [number, number][] = [[0, lines.length - 1]];
  const scopes = segments.slice(0, -1);
  const last = segments[segments.length - 1];
  for (const seg of scopes) {
    const next: [number, number][] = [];
    for (const [lo, hi] of ranges) {
      for (let i = lo; i <= hi; i++) {
        const t = lines[i].trim();
        const d = declared(lang, t);
        const opens = d ? d.scope && d.name === seg : lang === 'rust' && RUST_IMPL.exec(t)?.[1] === seg;
        if (opens) next.push([i, extent(lines, i)]);
      }
    }
    if (next.length === 0) return undefined;
    ranges = next;
  }
  const scoped = scopes.length > 0;
  const items: number[] = [];
  const members: number[] = [];
  for (const [lo, hi] of ranges) {
    // A scope's own opening line is not inside it.
    for (let i = scoped ? lo + 1 : lo; i <= hi; i++) {
      const t = lines[i].trim();
      if (declared(lang, t)?.name === last) items.push(i);
      else if (scoped && isMember(t, last)) members.push(i);
    }
  }
  const at = shallowest(lines, items) ?? shallowest(lines, members);
  return at === undefined ? undefined : [at, extent(lines, at)];
}

/** A line that says nothing in TOML or YAML. */
const isQuiet = (line: string) => line.trim() === '' || line.trim().startsWith('#');

/** The last line before `end` that says something, not before `from`. */
function lastLoud(lines: string[], from: number, end: number): number {
  for (let j = end - 1; j >= from; j--) if (!isQuiet(lines[j])) return j;
  return from;
}

/** The name in a `[table]` or `[[table]]` header. A header is not indented. */
function tomlHeader(line: string): string | undefined {
  if (!line.startsWith('[') || !line.trimEnd().endsWith(']')) return undefined;
  const m = /^\[\[(.*?)\]\]/.exec(line) ?? /^\[(.*?)\]/.exec(line);
  return m?.[1].trim();
}

function resolveToml(lines: string[], symbol: string): [number, number] | undefined {
  const headers: [number, string][] = [];
  lines.forEach((l, i) => {
    const h = tomlHeader(l);
    if (h !== undefined) headers.push([i, h]);
  });
  const bodyEnd = (i: number) => lastLoud(lines, i, headers.find(([j]) => j > i)?.[0] ?? lines.length);
  const table = headers.find(([, h]) => h === symbol);
  if (table) return [table[0], bodyEnd(table[0])];
  // The longest table first, so `a.b.key` reads `key` of `[a.b]` before `b.key` of `[a]`.
  const tries: [string, string][] = [];
  for (let i = symbol.length - 1; i >= 0; i--) {
    if (symbol[i] === '.') tries.push([symbol.slice(0, i), symbol.slice(i + 1)]);
  }
  tries.push(['', symbol]);
  for (const [name, key] of tries) {
    let lo = 0;
    let hi = headers[0]?.[0] ?? lines.length;
    if (name !== '') {
      const h = headers.find(([, header]) => header === name);
      if (!h) continue;
      lo = h[0] + 1;
      hi = bodyEnd(h[0]) + 1;
    }
    for (let i = lo; i < Math.min(hi, lines.length); i++) {
      const t = lines[i].trimStart();
      if (!t.startsWith(key) || !t.slice(key.length).trimStart().startsWith('=')) continue;
      const opens = t.trimEnd().endsWith('[') || t.trimEnd().endsWith('{');
      return [i, opens ? extent(lines, i) : i];
    }
  }
  return undefined;
}

/** The key a YAML line sets, with a list marker and quotes dropped. */
function yamlKey(line: string): string | undefined {
  let t = line.trimStart();
  if (t.startsWith('- ')) t = t.slice(2).trimStart();
  const colon = t.indexOf(':');
  if (colon === -1) return undefined;
  const rest = t.slice(colon + 1);
  if (!(rest === '' || rest.startsWith(' '))) return undefined;
  return t.slice(0, colon).trim().replace(/^["']+|["']+$/g, '');
}

function resolveYaml(lines: string[], symbol: string): [number, number] | undefined {
  if (lines.length === 0) return undefined;
  let lo = 0;
  let hi = lines.length - 1;
  let found: [number, number] | undefined;
  for (const seg of symbol.split('.')) {
    if (lo > hi) return undefined;
    const hits: number[] = [];
    for (let i = lo; i <= hi; i++) if (!isQuiet(lines[i]) && yamlKey(lines[i]) === seg) hits.push(i);
    const at = shallowest(lines, hits);
    if (at === undefined) return undefined;
    const own = indent(lines[at]);
    const listed = lines[at].trimStart().startsWith('- ');
    let end = hi + 1;
    for (let j = at + 1; j <= hi; j++) {
      if (isQuiet(lines[j])) continue;
      const item = indent(lines[j]) === own && !listed && lines[j].trimStart().startsWith('- ');
      if (indent(lines[j]) <= own && !item) {
        end = j;
        break;
      }
    }
    const last = lastLoud(lines, at, end);
    found = [at, last];
    lo = at + 1;
    hi = last;
  }
  return found;
}

/**
 * The lines `symbol` names in the file at `path`, whose content is `text`.
 *
 * `null` is a symbol the file does not define. `undefined` is a file in which no symbol can
 * be named at all.
 */
export function resolveSymbol(path: string, text: string, symbol: string): Lines | null | undefined {
  const lang = languageOf(path);
  if (!lang) return undefined;
  // As Rust's `str::lines` reads it: a final newline ends the last line and opens no other.
  const lines = text.split('\n').map((l) => l.replace(/\r$/, ''));
  if (lines[lines.length - 1] === '') lines.pop();
  const found =
    lang === 'toml' ? resolveToml(lines, symbol)
    : lang === 'yaml' ? resolveYaml(lines, symbol)
    : resolveCode(lang, path, lines, symbol);
  return found ? { start: lead(lang, lines, found[0]) + 1, end: found[1] + 1 } : null;
}

/** `#L12` or `#L12-L19`, as GitHub reads it. */
export function lineAnchor({ start, end }: Lines): string {
  return start === end ? `#L${start}` : `#L${start}-L${end}`;
}
