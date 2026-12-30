import { existsSync, readFileSync, statSync } from 'node:fs';
import { dirname, relative, resolve, sep } from 'node:path';

import { artifactKind, previewId } from './previews.ts';
import { lineAnchor, resolveSymbol } from './symbol-citations.ts';

/**
 * Relative links in `docs/` point at repository paths, because `docs/` is read on
 * GitHub as well as here. `[the constitution](../../yidam/prelude/CONSTITUTION.md)`
 * and `[RFC-0005](0005-mcp-tool-contract.md)` are correct there and 404 on a
 * rendered site, which is 147 dead links across this corpus — most of the outbound
 * navigation the docs have.
 *
 * Rewriting them at render time keeps one spelling in the source. Each link is
 * resolved against the file it appears in and sent to whichever surface actually
 * holds the target:
 *
 *   - a diagram in public/     → its asset URL under this build’s base
 *   - another published page  → its route on this site
 *   - anything else in the repo → the file on GitHub
 *   - nothing at all           → a build failure, because it is dead on GitHub too
 *
 * A link to a source file may name a symbol in it, `file.rs#symbol` (#2693). The symbol is
 * resolved here to the lines it is on in this tree, so the link lands on the code and no
 * line number is written in `docs/`. See symbol-citations.ts for what a symbol is. A symbol
 * the file does not define is a build failure too.
 *
 * The last one is why this is a plugin and not a find-and-replace: a link that
 * resolves to no file is a defect wherever it is read, and the docs build is the
 * only thing in CI that looks at these links at all.
 */

/** Where the plugin reads the id of the page being rendered. */
export const SOURCE_ID = '__yidamDocId';

/**
 * The example corpus pages (#2099), by the one address they are written with in `docs/`.
 *
 * They are built by `scripts/corpora.mjs` and are no file in the repository, so a relative
 * link would be dead on GitHub. The absolute one names `main`, which has them as soon as the
 * page doing the linking is deployed; here it is pointed at this build's own copy, so a
 * reader stays in the version they are reading.
 */
export const CORPORA_URL = 'https://yidam.rigp.ai/docs/main/corpora/';

/**
 * GitHub's line anchors (`#L27`, `#L107-L120`) address lines of a source file.
 * They mean nothing on a rendered page, so a link carrying one to a published
 * page keeps the page and drops the anchor: the reader lands on the right
 * document, on this site, instead of being sent out to the repository.
 */
const LINE_ANCHOR = /^#L\d+(?:-L\d+)?$/;

const EXTERNAL = /^(?:[a-z][a-z0-9+.-]*:|\/\/|\/|#)/i;

interface HastNode {
  type: string;
  value?: string;
  tagName?: string;
  properties?: Record<string, unknown>;
  children?: HastNode[];
}

export interface RewriteOptions {
  /** Absolute path to the repository root. */
  repoRoot: string;
  /** Absolute path to `docs/`. */
  docsDir: string;
  /** Page ids this site builds — see docs-source.ts. */
  published: Set<string>;
  /** Astro's `base`, e.g. `/docs`. */
  base: string;
  /** e.g. `https://github.com/goedelsoup/yidam` */
  repoUrl: string;
  /** Branch the site is built from. */
  branch: string;
  previews?: Map<string, Set<string>>;
}

function walk(node: HastNode, visit: (n: HastNode) => void) {
  visit(node);
  for (const child of node.children ?? []) walk(child, visit);
}

/** Markdown percent-encodes a link target containing a space; the filesystem does not. */
function decodePath(path: string): string {
  if (!path.includes('%')) return path;
  try {
    return decodeURIComponent(path);
  } catch {
    return path;
  }
}

function isInside(parent: string, child: string): boolean {
  const rel = relative(parent, child);
  return rel !== '' && !rel.startsWith('..') && !rel.startsWith(sep);
}

// The same text describes the standalone vector and the reflowable alternative.
// These authored SVGs use plain text title/desc elements. Emit HAST text nodes
// so that SVG markup can never become part of the surrounding document.
function diagramDetails(path: string): HastNode {
  const svg = readFileSync(path, 'utf8');
  const title = svg.match(/<title id="title">([^<]+)<\/title>/)?.[1];
  const desc = svg.match(/<desc id="desc">([^<]+)<\/desc>/)?.[1];
  if (!title || !desc) throw new Error(`Missing diagram title or description in ${path}`);
  return {
    type: 'element', tagName: 'details', properties: { className: ['diagram-text'] },
    children: [
      { type: 'element', tagName: 'summary', children: [{ type: 'text', value: `Text version · ${title}` }] },
      { type: 'element', tagName: 'p', children: [{ type: 'text', value: desc }] },
    ],
  };
}

export function rewriteRepoLinks(opts: RewriteOptions) {
  const prefix = opts.base.replace(/\/+$/, '');

  const publicDir = resolve(opts.repoRoot, 'yidam/web/docs/public');

  return function attach() {
    return function transform(tree: HastNode, file: { data?: any; path?: string }) {
      const sourceId: string | undefined = file?.data?.astro?.frontmatter?.[SOURCE_ID];
      if (!sourceId) return;

      // Our Markdown supplies the page title in place of Starlight's H1.
      // Give Skip to content and Overview a visible keyboard target while
      // preserving Astro's generated permalink on the heading itself.
      const title = tree.children?.find(child => child.tagName === 'h1');
      if (title) {
        title.children = [{
          type: 'element', tagName: 'span', properties: { id: '_top', tabIndex: -1 },
          children: title.children,
        }];
      }

      // Landing pages start with a short list of tasks, also readable in plain Markdown.
      if (['index', 'guides', 'reference', 'rfcs/README', 'research/README'].includes(sourceId)) {
        const choices = tree.children?.find(child => child.tagName === 'ul');
        if (choices) choices.properties = { className: ['starting-points'] };
      }

      const sourceDir = dirname(resolve(opts.docsDir, `${sourceId}.md`));
      const dead: string[] = [];
      const lost: string[] = [];
      const details = new Map<HastNode, HastNode>();

      const github = `${opts.repoUrl}/blob/${opts.branch}/`;
      const paths = new Set<string>();
      opts.previews?.set(sourceId, paths);
      function annotate(node: HastNode, path: string) {
        const kind = artifactKind(path);
        if (!kind || !opts.previews) return;
        paths.add(path);
        Object.assign(node.properties!, {
          'data-yidam-kind': kind, 'data-yidam-preview': previewId(path), 'aria-haspopup': 'dialog',
        });
      }

      walk(tree, (node) => {
        if (node.type !== 'element' || (node.tagName !== 'a' && node.tagName !== 'img')) return;
        const attr = node.tagName === 'img' ? 'src' : 'href';
        const href = node.properties?.[attr];
        if (typeof href !== 'string' || href === '') return;

        if (attr === 'href' && href.startsWith(CORPORA_URL)) {
          const rest = href.slice(CORPORA_URL.length);
          const name = rest.split(/[/#?]/)[0];
          if (name === '' || !existsSync(resolve(opts.repoRoot, 'examples', name, '.yidam'))) {
            dead.push(href);
            return;
          }
          node.properties!.href = `${prefix}/corpora/${rest}`;
          return;
        }
        if (EXTERNAL.test(href)) {
          if (attr === 'href' && href.startsWith(github)) {
            const path = decodePath(href.slice(github.length).split(/[?#]/)[0]);
            const target = resolve(opts.repoRoot, path);
            if (isInside(opts.repoRoot, target) && existsSync(target) && statSync(target).isFile()) {
              annotate(node, relative(opts.repoRoot, target).split(sep).join('/'));
            }
          }
          return;
        }

        const hash = href.indexOf('#');
        const path = hash === -1 ? href : href.slice(0, hash);
        const fragment = hash === -1 ? '' : href.slice(hash);
        if (path === '') return;

        const target = resolve(sourceDir, decodePath(path));
        if (!isInside(opts.repoRoot, target) || !existsSync(target)) {
          dead.push(href);
          return;
        }

        // The embedded image and its full-size link share a path on GitHub and on Pages.
        if (isInside(publicDir, target) && statSync(target).isFile()) {
          const asset = relative(publicDir, target).split(sep).map(encodeURIComponent).join('/');
          if (attr === 'href' && /^diagrams\/[\w-]+\.svg$/.test(asset)) {
            details.set(node, diagramDetails(target));
          }
          node.properties![attr] = `${prefix}/${asset}${fragment}`;
          return;
        }
        if (attr === 'src') {
          throw new Error(`docs/${sourceId}.md: local image ${href} must be in yidam/web/docs/public/`);
        }

        if (isInside(opts.docsDir, target) && target.endsWith('.md')) {
          const id = relative(opts.docsDir, target).replace(/\.md$/, '').split(sep).join('/');
          if (opts.published.has(id)) {
            const anchor = LINE_ANCHOR.test(fragment) ? '' : fragment;
            node.properties!.href = `${prefix}/${id}/${anchor}`;
            return;
          }
        }

        const kind = statSync(target).isDirectory() ? 'tree' : 'blob';
        const repoPath = relative(opts.repoRoot, target).split(sep).join('/');
        if (kind === 'blob') annotate(node, repoPath);
        let anchor = fragment;
        // A heading of a Markdown file is an anchor GitHub already resolves.
        if (kind === 'blob' && fragment.length > 1 && !LINE_ANCHOR.test(fragment) && !target.endsWith('.md')) {
          const symbol = decodePath(fragment.slice(1));
          const lines = resolveSymbol(repoPath, readFileSync(target, 'utf8'), symbol);
          if (!lines) {
            lost.push(lines === null
              ? `${href}: ${repoPath} defines no \`${symbol}\``
              : `${href}: no symbol can be named in ${repoPath}`);
            return;
          }
          anchor = lineAnchor(lines);
        }
        node.properties!.href = `${opts.repoUrl}/${kind}/${opts.branch}/${repoPath}${anchor}`;
      });

      if (details.size && tree.children) {
        tree.children = tree.children.flatMap((block) => {
          if (block.tagName === 'table') {
            block.properties = { ...block.properties, tabIndex: 0 };
          }
          const link = block.children?.find(child => details.has(child));
          return link ? [block, details.get(link)!] : [block];
        });
      }

      if (dead.length > 0) {
        throw new Error(
          `docs/${sourceId}.md links to ${dead.length} path(s) that do not exist:\n` +
            dead.map((d) => `  ${d}`).join('\n') +
            `\nThese are broken on GitHub too. Fix the link or delete it.`,
        );
      }
      if (lost.length > 0) {
        throw new Error(
          `docs/${sourceId}.md cites ${lost.length} symbol(s) that cannot be resolved to lines:\n` +
            lost.map((d) => `  ${d}`).join('\n') +
            `\nName the symbol as it is now, and the file it is in now.`,
        );
      }
    };
  };
}
