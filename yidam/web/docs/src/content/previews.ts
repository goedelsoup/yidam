import { createHash } from 'node:crypto';
import { existsSync, readFileSync, realpathSync } from 'node:fs';
import { posix, resolve, sep } from 'node:path';
import { parse } from 'yaml';
import { unified } from 'unified';
import remarkParse from 'remark-parse';
import remarkRehype from 'remark-rehype';
import stringify from 'rehype-stringify';

export function artifactKind(path: string) {
  if (/^(.+\/)?\.yidam\/corpus\/[^/]+\.ont\.yml$/.test(path)) return 'class';
  if (/^(.+\/)?\.yidam\/corpus\/[^/]+\/.+\.yml$/.test(path)) return 'node';
  if (/^(.+\/)?\.yidam\/catalog\/.+\.md$/.test(path)) return 'source';
}

// Flat filenames also work on hosts that exclude dot directories.
export const previewId = (path: string) => createHash('sha256').update(path).digest('hex').slice(0, 24);

type Row = { name: string; value: string; note?: string; href?: string; id?: string };
export interface Preview {
  kind: 'class' | 'node' | 'source';
  title: string;
  corpus: string;
  path: string;
  description: string;
  sections: { title: string; rows: Row[] }[];
  notes: string;
}

// Keep prose formatting without raw HTML, remote images or file-relative Markdown links.
// Navigable links come from the structured relationships and source locations below.
const markdown = unified().use(remarkParse).use(remarkRehype, {
  handlers: {
    link: (state, node) => state.all(node),
    image: (_state, node) => ({ type: 'text', value: node.alt ?? '' }),
    linkReference: (state, node) => state.all(node),
    imageReference: (_state, node) => ({ type: 'text', value: node.alt ?? '' }),
  },
}).use(stringify);
const prose = (text = '') => String(markdown.processSync(text));
const display = (value: unknown) => typeof value === 'object' ? JSON.stringify(value) : String(value);

export function buildPreviews(root: string, paths: Iterable<string>, github: string) {
  const pending = new Set(paths);
  const previews = new Map<string, Preview>();
  const repo = realpathSync(root);

  // A Set iterator visits newly added targets once, including in cyclic graphs.
  for (const path of pending) {
    const kind = artifactKind(path);
    if (!kind) continue;
    const file = resolve(repo, path);
    if (!realpathSync(file).startsWith(repo + sep)) throw new Error(`Outside repository: ${path}`);
    const raw = readFileSync(file, 'utf8');
    const front = kind === 'source' && raw.match(/^---\r?\n([\s\S]*?)\r?\n---(?:\r?\n|$)/);
    const body = kind === 'source' ? raw.slice(front ? front[0].length : 0).trimStart() : '';
    const heading = body.match(/^# (.+)\r?\n/);
    const data = parse(front ? front[1] : kind === 'source' ? '' : raw) ?? {};
    const [base, short] = path.split('.yidam/');
    const preview: Preview = {
      kind, corpus: posix.basename(base), path: short,
      title: heading?.[1] ?? data.label ?? data.title ?? data.name ?? posix.basename(path),
      description: prose(data.description), sections: [],
      notes: prose(body.slice(heading?.[0].length ?? 0)),
    };
    previews.set(previewId(path), preview);
    function section(title: string, rows: Row[]) {
      if (rows.length) preview.sections.push({ title, rows });
    }
    function relation(name: string, target: string, note?: string): Row {
      const value = posix.join(posix.dirname(path), target);
      if (!value.startsWith(base + '.yidam/') || !artifactKind(value) || !existsSync(resolve(repo, value))) {
        return { name, value: target, note };
      }
      pending.add(value);
      return { name, value, note, id: previewId(value), href: github + value };
    }

    if (kind === 'class') {
      const properties: Row[] = [];
      for (const field of data.properties ?? []) {
        const flags = [field.type, field.required && 'required', field.retrievable && 'retrievable'];
        properties.push({ name: field.name, value: flags.filter(Boolean).join(' · '),
          note: [field.description, field.values?.join(', ')].filter(Boolean).join(' ') });
      }
      section('Properties', properties);
      const edges: Row[] = [];
      for (const edge of data.edges ?? []) {
        edges.push(relation(edge.relationship + (edge.direction === 'in' ? ' ←' : ' →'),
          edge.target + '.ont.yml', edge.description));
      }
      section('Permitted relationships', edges);
    } else if (kind === 'node') {
      section('Properties', Object.entries(data.properties ?? {}).map(([name, value]) => ({ name, value: display(value) })));
      const links: Row[] = [];
      for (const link of data.links ?? []) links.push(relation(link.relationship, link.target, link.claim_tag));
      if (data.class && !links.some(link => link.name === 'instance-of')) {
        links.unshift(relation('instance-of', posix.relative(posix.dirname(path), base + '.yidam/corpus/' + data.class + '.ont.yml')));
      }
      section('Relationships', links);
    } else {
      const fields = ['type', 'obtained', 'retrieved', 'ttl_days', 'license'];
      section('Provenance', fields.filter(name => data[name] !== undefined && data[name] !== null).map(name => ({ name, value: display(data[name]) })));
      const locations: Row[] = [];
      for (const item of data.location ?? (data.url ? [{ kind: 'url', value: data.url }] : [])) {
        locations.push({ name: item.kind, value: item.value, note: item.description,
          href: item.kind === 'url' && /^https?:\/\//i.test(item.value) ? item.value : undefined });
      }
      section('Locations', locations);
    }
  }
  for (const preview of previews.values()) {
    for (const section of preview.sections) {
      for (const row of section.rows) if (row.id) row.value = previews.get(row.id)!.title;
    }
  }
  return previews;
}
