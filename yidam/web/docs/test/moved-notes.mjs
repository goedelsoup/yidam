// A link to a note that has moved off `upgrading/` still reaches it (#2784).
// The quality render suite already builds every page, so share its output: the script is run as
// the page carries it, against the headings the other pages were really given.
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import vm from 'node:vm';
import { createMarkdownProcessor } from '@astrojs/markdown-remark';
import { movedNotes } from '../src/content/moved-notes.ts';

const headingIds = html => [...html.matchAll(/<h[23] id="([^"]+)"/g)].map(([, id]) => id);

/** Where a reader arriving at `upgrading/#<id>` is sent, or `undefined` for nowhere. */
function follow(html, id) {
  const script = html.match(/<script>(\(\(\) => \{\s*const slug = [\s\S]*?)<\/script>/)?.[1];
  assert.ok(script, 'upgrading/ carries no script for moved notes');
  let target;
  const location = { hash: `#${encodeURIComponent(id)}`, search: '', replace: to => { target = to; } };
  vm.runInNewContext(script, { location });
  return target;
}

/**
 * A heading shown in a code block is no note, and does not hide the ones after it (#3079).
 *
 * No real page has one, so this is a page of its own, read as `docs-loader.ts` reads them all.
 */
export async function checkFencedHeadings() {
  const processor = await createMarkdownProcessor({ syntaxHighlight: false });
  const blocks = [
    '```md\n## Shown\n```',
    '~~~md\n## Shown\n~~~',
    '````md\n```md\n## Shown\n```\n## Shown\n````',
    '- Write:\n\n  ```md\n  ## Shown\n  ```',
  ];
  for (const block of blocks) {
    const { metadata } = await processor.render(`# Notes\n\n## cli/v0.1.0\n\n${block}\n\n### After\n`);
    const html = movedNotes(new Map([
      ['upgrading', []],
      ['upgrading-0-0-to-0-4', metadata.headings.map(h => h.slug)],
    ]));
    assert.equal(follow(html, 'after'), '../upgrading-0-0-to-0-4/#after', block);
    assert.equal(follow(html, 'shown'), undefined, block);
  }
}

export function checkMovedNotes(dir) {
  const page = id => readFileSync(join(dir, id, 'index.html'), 'utf8');
  const main = page('upgrading');
  const sentTo = id => follow(main, id);

  const here = new Set(headingIds(main));
  assert.ok(here.size > 0, 'upgrading/ has no headings');
  for (const id of here) assert.equal(sentTo(id), undefined, id);
  assert.equal(sentTo('no-such-note'), undefined);

  const ranges = readdirSync(dir).filter(name => /^upgrading-\d/.test(name));
  assert.ok(ranges.length > 0, 'no range page was built');
  let moved = 0;
  for (const range of ranges) {
    for (const id of headingIds(page(range))) {
      if (here.has(id)) continue;
      const to = sentTo(id);
      assert.ok(to, `${range}#${id} is not reached from upgrading/#${id}`);
      const [path, hash] = to.split('#');
      assert.ok(headingIds(page(path.slice('../'.length, -1))).includes(decodeURIComponent(hash)), to);
      moved++;
    }
  }
  assert.ok(moved > 0, 'no moved note was checked');
  return moved;
}
