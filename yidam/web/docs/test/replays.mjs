import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createMarkdownProcessor } from '@astrojs/markdown-remark';
import { addReplays } from '../src/content/replays.ts';
import data from '../src/content/replays.json' with { type: 'json' };

const processor = await createMarkdownProcessor({ syntaxHighlight: false });
for (const [id, groups] of Object.entries({
  'new-evidence': { evidence: 6 },
  'across-repositories': { citations: 5 },
  'trace-a-claim': { audience: 6, trace: 2 },
})) {
  const md = readFileSync(new URL(`../../../../docs/${id}.md`, import.meta.url), 'utf8');
  const { code } = await processor.render(md);
  const html = addReplays(id, code);
  assert.ok(!html.includes('<!-- replay:'));
  assert.throws(() => addReplays(id, ''), /needs one/);
  assert.equal(html.match(/<legend>/g).length, Object.keys(groups).length);
  for (const [key, size] of Object.entries(groups)) {
    const controls = [...html.matchAll(new RegExp(`name="replay-${key}" aria-controls="([^"]+)"( checked)?`, 'g'))];
    assert.equal(controls.length, size);
    assert.ok(size <= 6, 'extend the CSS panel selectors before adding another choice');
    assert.ok(html.lastIndexOf(`name="replay-${key}"`) < html.indexOf(`id="replay-${key}-0"`));
    assert.ok(html.includes(`aria-describedby="replay-${key}-prompt"`));
    assert.equal(controls.filter(m => m[2]).length, 1);
    assert.ok(controls[0][2]);
    for (const [i, [, target]] of controls.entries()) {
      assert.equal(target, `replay-${key}-${i}`);
      assert.equal(html.split(`id="${target}"`).length, 2);
      assert.ok(html.includes(`id="${target}" class="replay-result" role="group" tabindex="0"`));
      assert.ok(html.includes(`aria-labelledby="${target}-label"`));
      assert.equal(html.split(`aria-describedby="${target}-note"`).length, 3);
      for (const suffix of ['label', 'note']) {
        assert.equal(html.split(`id="${target}-${suffix}"`).length, 2);
      }
    }
  }
}

// The direct citation goes stale before the downstream conclusion is repaired.
const value = (state, i) => state.rows[i][1];
assert.notEqual(value(data.evidence[0], 1), value(data.evidence[1], 1));
assert.equal(value(data.evidence[0], 3), value(data.evidence[3], 3));
assert.notEqual(value(data.evidence[3], 3), value(data.evidence[5], 3));
assert.deepEqual(data.citations.map(c => value(c, 2)), [
  'Clean', 'Clean', 'warn / external-citation-pin-moved',
  'error / external-citation-span-drift · warn / external-citation-pin-moved', 'Clean',
]);
assert.deepEqual(data.audience.map(a => a.note.split(' ')[0]),
  ['Passed', 'Blocked', 'Passed', 'Blocked', 'Passed', 'Blocked']);
assert.match(data.audience[5].note, /derive-span-drift/);
for (const [i, citation] of [data.citations[0], data.citations[4]].entries()) {
  assert.equal(data.trace[i].rows[2][0].split(' · ')[1], citation.rows[0][0].split(' · ')[1]);
  assert.equal(value(data.trace[i], 2), value(citation, 1));
}
assert.equal(value(data.trace[0], 3), value(data.trace[1], 3));
assert.notEqual(value(data.trace[0], 0), value(data.trace[1], 0));
