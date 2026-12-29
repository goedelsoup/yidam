// A link to a note that has moved off `upgrading/` still reaches it (#2784).
// The quality render suite already builds every page, so share its output: the script is run as
// the page carries it, against the headings the other pages were really given.
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import vm from 'node:vm';

const headingIds = html => [...html.matchAll(/<h[23] id="([^"]+)"/g)].map(([, id]) => id);

export function checkMovedNotes(dir) {
  const page = id => readFileSync(join(dir, id, 'index.html'), 'utf8');
  const main = page('upgrading');
  const script = main.match(/<script>(\(\(\) => \{\s*const slug = [\s\S]*?)<\/script>/)?.[1];
  assert.ok(script, 'upgrading/ carries no script for moved notes');

  /** Where a reader arriving at `upgrading/#<id>` is sent, or `undefined` for nowhere. */
  function sentTo(id) {
    let target;
    const location = { hash: `#${encodeURIComponent(id)}`, search: '', replace: to => { target = to; } };
    vm.runInNewContext(script, { location });
    return target;
  }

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
