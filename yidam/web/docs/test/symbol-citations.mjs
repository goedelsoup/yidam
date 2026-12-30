// A symbol citation resolves to the same lines here as in the gate (#2693).
//
// `symbol-citations.json` is read twice: by this file, for the resolver the site is built
// with, and by `yidam/cli/tests/gates/line_citations.rs`, for the one that holds `docs/` to
// symbols that exist. A case added there is held on both sides.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createMarkdownProcessor } from '@astrojs/markdown-remark';

import { SOURCE_ID, rewriteRepoLinks } from '../src/content/rewrite-repo-links.ts';
import { lineAnchor, resolveSymbol } from '../src/content/symbol-citations.ts';

const files = JSON.parse(readFileSync(new URL('./symbol-citations.json', import.meta.url), 'utf8'));

let checked = 0;
for (const { file, text, cases } of files) {
  for (const { symbol, range } of cases) {
    const got = resolveSymbol(file, text.join('\n'), symbol);
    assert.deepEqual(got ? [got.start, got.end] : got, range, `${file}#${symbol}`);
    checked += 1;
  }
}
assert.ok(checked > 30, `only ${checked} shared cases were read`);

// A file whose language has no resolver has no symbol, which is not the same as a missing one.
assert.equal(resolveSymbol('a/b.json', '{}', 'key'), undefined);
assert.equal(resolveSymbol('a/b.rs', 'fn other() {}\n', 'key'), null);

// A final newline opens no line, so the last line is where Rust counts it.
assert.deepEqual(resolveSymbol('a/b.rs', 'fn key() {\n}\n', 'key'), { start: 1, end: 2 });
assert.deepEqual(resolveSymbol('a/b.rs', 'fn key() {\r\n}\r\n', 'key'), { start: 1, end: 2 });

assert.equal(lineAnchor({ start: 4, end: 4 }), '#L4');
assert.equal(lineAnchor({ start: 4, end: 9 }), '#L4-L9');

// The rendered link carries the lines the symbol is on in this tree, and no line is written
// in the page. The file cited is this test's own subject, so the expectation is computed.
const repoRoot = fileURLToPath(new URL('../../../../', import.meta.url));
const cited = 'yidam/web/docs/src/content/symbol-citations.ts';
const processor = await createMarkdownProcessor({
  syntaxHighlight: false,
  rehypePlugins: [
    rewriteRepoLinks({
      repoRoot, docsDir: join(repoRoot, 'docs'), base: '/yidam', published: new Set(),
      repoUrl: 'https://github.com/goedelsoup/yidam', branch: 'main',
    }),
  ],
});
const render = (markdown) => processor.render(markdown, { frontmatter: { [SOURCE_ID]: 'style-guide' } });
const here = resolveSymbol(cited, readFileSync(join(repoRoot, cited), 'utf8'), 'resolveSymbol');
assert.ok(here && here.end > here.start, 'the resolver does not find its own entry point');
const { code } = await render(`See [\`resolveSymbol\`](../${cited}#resolveSymbol).`);
assert.ok(
  code.includes(`href="https://github.com/goedelsoup/yidam/blob/main/${cited}${lineAnchor(here)}"`),
  code,
);
// A heading of a Markdown file outside the site is GitHub's to resolve, and is left as written.
const heading = await render('See [the model](../yidam/prelude/GRAPH.md#commit-vocabulary).');
assert.ok(heading.code.includes('/blob/main/yidam/prelude/GRAPH.md#commit-vocabulary"'), heading.code);
// A symbol that is gone fails the build, and the failure names the citation and the file.
await assert.rejects(
  render(`See [\`gone\`](../${cited}#noSuchSymbol).`),
  (e) => e.message.includes(`${cited} defines no \`noSuchSymbol\``) && e.message.includes('docs/style-guide.md'),
);
await assert.rejects(
  render('See [the pin](../yidam/web/docs/package.json#scripts).'),
  /no symbol can be named in yidam\/web\/docs\/package\.json/,
);

console.log(`symbol-citations: ${checked} shared cases resolve as the gate resolves them`);
