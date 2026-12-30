// Keep inline previews independent of nested links and SVG support in Markdown viewers.
// The published site must keep both the PNG and the vector link under its version prefix.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createMarkdownProcessor } from '@astrojs/markdown-remark';
import sharp from 'sharp';
import { SOURCE_ID, rewriteRepoLinks } from '../src/content/rewrite-repo-links.ts';

const repoRoot = fileURLToPath(new URL('../../../../', import.meta.url));
const docsDir = join(repoRoot, 'docs');
const guides = {
  'visual-guide': ['repository', 'low-flow', 'gate', 'phase', 'bootstrap'],
  'inside-a-query': ['query-engine', 'query-walk', 'query-snapshots', 'git-objects'],
  'inside-retrieval': ['retrieval-index', 'retrieval-ranks', 'retrieval-anchor', 'retrieval-budget'],
  'inside-a-proposal': ['proposal-call', 'proposal-index', 'proposal-gate', 'proposal-history'],
  'agent-walkthrough': ['agent-gap', 'agent-review', 'agent-refresh'],
  'two-agents': ['team-race', 'team-review', 'team-merge'],
  'when-agents-disagree': ['claims-merge', 'claims-evidence', 'claims-rounds', 'claims-check'],
  'anatomy-of-a-tag': ['tag-marker', 'tag-scope', 'tag-history', 'tag-reach'],
  'new-evidence': ['evidence-clocks', 'evidence-impact', 'evidence-history'],
  'across-repositories': ['tonpa-boundary', 'tonpa-pin', 'tonpa-history'],
  'trace-a-claim': ['trace-sources', 'trace-standing', 'trace-cascade'],
  'bootstrap-flow': ['bootstrap'],
  'git-branch-model': ['phase'],
};

for (const id of Object.keys(guides)) {
  const source = readFileSync(join(docsDir, `${id}.md`), 'utf8');
  const images = [...source.matchAll(/^!\[[^\]]+\]\(([^)]+\.png)\)$/gm)];
  assert.deepEqual(images.map((m) => m[1]), guides[id].map((name) =>
    `../yidam/web/docs/public/diagrams/${name}.png`), id);
  for (const [, path] of images) {
    const preview = await sharp(join(docsDir, path)).metadata();
    assert.equal(preview.format, 'png');
    assert.equal(preview.width, 1200);
  }
}

for (const base of ['/yidam', '/yidam/main', '/yidam/v0.7']) {
  const processor = await createMarkdownProcessor({
    syntaxHighlight: false,
    rehypePlugins: [
      rewriteRepoLinks({
        repoRoot, docsDir, base, published: new Set(),
        repoUrl: 'https://github.com/goedelsoup/yidam', branch: 'main',
      }),
    ],
  });
  for (const [id, diagrams] of Object.entries(guides)) {
    const guide = readFileSync(join(docsDir, `${id}.md`), 'utf8');
    const { code } = await processor.render(guide, { frontmatter: { [SOURCE_ID]: id } });
    assert.equal(code.match(/<details class="diagram-text">/g)?.length, diagrams.length);
    assert.ok(!code.includes('<table>'), `${id} has a table without keyboard access`);
    for (const name of diagrams) {
      const url = `${base}/diagrams/${name}`;
      assert.ok(code.includes(`<img src="${url}.png" alt="`), url);
      assert.ok(code.includes(`<a href="${url}.svg">`), url);
      const svg = readFileSync(new URL(`../public/diagrams/${name}.svg`, import.meta.url), 'utf8');
      assert.ok(svg.includes('aria-labelledby="title" aria-describedby="desc"'), name);
      const description = svg.match(/<desc id="desc">([^<]+)<\/desc>/)?.[1];
      assert.ok(description && code.includes(`<p>${description}</p>`), name);
      assert.ok(!code.includes(`src="${url}.png" alt=""`), name);
    }
  }
}
