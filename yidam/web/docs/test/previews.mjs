import assert from 'node:assert/strict';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createMarkdownProcessor } from '@astrojs/markdown-remark';
import { artifactKind, buildPreviews, previewId } from '../src/content/previews.ts';
import { SOURCE_ID, rewriteRepoLinks } from '../src/content/rewrite-repo-links.ts';

const repoRoot = fileURLToPath(new URL('../../../../', import.meta.url));
const repoUrl = 'https://github.com/goedelsoup/yidam';
const github = repoUrl + '/blob/main/';
const node = 'examples/streamflow/.yidam/corpus/gage/canyon-outlet.yml';
const source = 'examples/streamflow/.yidam/catalog/usgs-nwis.md';
const schema = 'examples/streamflow/.yidam/corpus/gage.ont.yml';
const previews = new Map();
const processor = await createMarkdownProcessor({
  syntaxHighlight: false,
  rehypePlugins: [rewriteRepoLinks({
    repoRoot, docsDir: join(repoRoot, 'docs'), base: '/docs/main',
    published: new Set(), repoUrl, branch: 'main', previews,
  })],
});
const { code } = await processor.render([
  `[station](../${node}#L2)`, `[source](${github}${source}#notes)`, `[class](../${schema})`,
  `[other revision](${repoUrl}/blob/old/${node})`, '[prelude](../yidam/prelude/GRAPH.md)',
  '[directory](../examples/streamflow/.yidam/corpus/gage/)',
].join('\n'), { frontmatter: { [SOURCE_ID]: 'visual-guide' } });
assert.equal(code.match(/data-yidam-preview=/g).length, 3);
assert.ok(code.includes(`href="${github}${node}#L2"`));
assert.ok(code.includes(`href="${github}${source}#notes"`));
assert.deepEqual([...previews.get('visual-guide')], [node, source, schema]);
assert.equal(artifactKind('.yidam/decisions/change.yml'), undefined);

// Start from a node alone. It reaches the class, source, peers and a self-referencing class.
const graph = buildPreviews(repoRoot, [node], github);
const station = graph.get(previewId(node));
assert.equal(station.kind, 'node');
assert.equal(station.sections[0].rows.find(row => row.name === 'parameter').value, '00060');
assert.match(station.description, /\[inference\]/);
const rows = station.sections.find(section => section.title === 'Relationships').rows;
const follow = name => graph.get(rows.find(row => row.value === name).id);
assert.equal(follow('Gage').kind, 'class');
assert.equal(follow('Hydropeaking').kind, 'node');
assert.equal(follow('USGS NWIS').kind, 'source');
assert.match(follow('USGS NWIS').notes, /What this corpus takes/);
assert.equal(rows.find(row => row.name === 'sourced-from').href, github + source);
const concept = graph.get(follow('Gage').sections.at(-1).rows[0].id);
assert.equal(concept.title, 'Concept');
assert.equal(graph.get(concept.sections.at(-1).rows[0].id), concept);
console.log('Artifact previews preserve GitHub links and resolve the Streamflow graph.');
