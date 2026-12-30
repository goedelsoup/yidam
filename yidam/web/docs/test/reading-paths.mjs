// Exercise the rendered title slot, including Starlight's resolved link bases.
// The quality render suite already builds every page, so share its output.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { ROOT } from '../src/versions.mjs';

export function checkReadingPaths(dir, base = ROOT) {
  const index = readFileSync(join(dir, 'llms.txt'), 'utf8');
  const page = id => readFileSync(join(dir, id, 'index.html'), 'utf8');
  function group(title) {
    const section = index.split(`## ${title}\n`)[1]?.split('\n## ')[0];
    assert.ok(section, title);
    return [...section.matchAll(/^- .*\((https:\/\/[^)]+)\)$/gm)].map(([, url]) =>
      new URL(url).pathname.slice(base.length + 1, -1));
  }
  const chapters = group('Guides / How yidam works');
  const examples = group('Guides / Walkthroughs');
  const reference = ['CLI and tools', 'Older upgrade notes', 'Ontology', 'Governance', 'The model']
    .flatMap(name => group('Reference / ' + name));

  const rfcs = group('RFCs');
  const research = [
    ...group('Research'),
    ...group('Research / Ontology-anchored path resolution'),
    ...group('Research / Ontology-anchored path resolution / Notes'),
    ...group('Research / Catching up a new corpus'),
  ];
  assert.equal(rfcs[0], 'rfcs/README');
  assert.equal(research[0], 'research/README');

  // Both Starlight links must reach a focusable target inside main,
  // on the title text. Keep the Markdown heading's own permalink.
  for (const id of ['', 'quickstart', 'guides', 'visual-guide', 'reference', ...rfcs, ...research]) {
    const html = page(id);
    const main = html.split('<main ')[1]?.split('</main>')[0];
    assert.equal(html.match(/\sid="_top"/g)?.length, 1, id);
    assert.match(html, /<a [^>]*href="#_top"[^>]*>Skip to content<\/a>/, id);
    assert.match(main, /<h1 [^>]*><span id="_top" tabindex="-1">.+?<\/span><\/h1>/s, id);
  }
  assert.match(page('quickstart'), /<h1 id="quickstart">/);
  assert.match(page('quickstart'), /href="#_top"[^>]*><span[^>]*>Overview<\/span>/);

  // Section links must work without expanding the sidebar, including on a
  // deep page. A section is current by location, its landing page by page.
  function header(id, active) {
    const nav = page(id).match(/<nav aria-label="Documentation sections"[^>]*>([\s\S]*?)<\/nav>/)?.[1];
    assert.ok(nav, id);
    assert.equal(nav.match(/aria-current=/g)?.length ?? 0, active ? 1 : 0, id);
    for (const slug of ['guides', 'reference', 'rfcs/README', 'research/README']) {
      const href = `href="${base}/${slug}/"`;
      assert.ok(nav.includes(href), id);
      if (slug === active) {
        const current = id === slug ? 'page' : 'location';
        assert.ok(nav.includes(`${href} aria-current="${current}"`), id);
      }
    }
  }
  const starts = {
    '': ['quickstart/', 'corpora/streamflow/', 'guides/', 'reference/'],
    guides: ['visual-guide/', 'corpora/streamflow/', 'quickstart/', 'first-corpus-by-hand/'],
    reference: ['cli-reference/', 'configuration/', 'mcp-server/#3-choose-the-right-tool', 'troubleshooting/'],
    'rfcs/README': ['#index', '#reading-order', '#status-legend', '#rfc-template'],
    'research/README': ['research/system/README/', 'research/system/notes/yidam-case/', 'research/rfc-0101-review/', 'research/unattended-rounds/README/'],
  };
  for (const [id, destinations] of Object.entries(starts)) {
    header(id, id);
    const choices = page(id).match(/<ul class="starting-points">([\s\S]*?)<\/ul>/)?.[1];
    assert.ok(choices, id);
    for (const target of destinations) {
      const href = target.startsWith('#') ? target : `${base}/${target}`;
      assert.ok(choices.includes(`href="${href}"`), target);
    }
  }
  assert.equal(group('Guides')[0], 'guides');
  assert.equal(group('Reference')[0], 'reference');

  // Each portal owns its sidebar. Compare every rendered destination
  // against the canonical groups, including order and any duplicates.
  for (const [ids, groups] of [
    [['guides', ...chapters, ...examples], 2], [['reference', ...reference], 5],
    [rfcs, 0], [research, 3],
  ]) {
    for (const [i, id] of ids.entries()) {
      header(id, ids[0]);
      const nav = page(id).match(/<sl-sidebar-state-persist[^>]*>([\s\S]*?)<\/sl-sidebar-state-persist>/)?.[1];
      assert.ok(nav, id);
      const links = [...nav.matchAll(/<a href="([^"]+)"/g)].map(match => match[1]);
      assert.deepEqual(links, ids.map(slug => `${base}/${slug}/`), id);
      assert.equal(nav.match(/aria-current="page"/g)?.length, 1, id);
      assert.equal(nav.match(/<details\b/g)?.length ?? 0, groups, id);
      const pagination = [...page(id).matchAll(/href="([^"]+)" rel="(prev|next)"/g)];
      const expected = [ids[i - 1], ids[i + 1]].filter(Boolean).map(slug => `${base}/${slug}/`);
      assert.deepEqual(pagination.map(match => match[1]), expected, id);
    }
  }

  // Use the published navigation inventory as an independent check on
  // Pagefind metadata, including the landing pages.
  for (const [kind, ids] of [
    ['How yidam works', chapters], ['Walkthrough', examples],
    ['Reference', ['reference', ...reference]], ['Guides', ['guides']],
    ['RFCs', rfcs], ['Research', research],
  ]) {
    for (const id of ids) {
      const body = page(id).split('data-pagefind-body')[1]?.split('</main>')[0];
      for (const attr of ['meta', 'filter']) {
        assert.ok(body?.includes(`data-pagefind-${attr}="kind:${kind}"`), id);
      }
      assert.ok(page(id).includes('aria-label="Search documentation"'), id);
    }
  }

  function related(id) {
    const nav = page(id).match(/<nav aria-label="Related pages"[^>]*>([\s\S]*?)<\/nav>/)?.[1];
    assert.ok(nav, id);
    assert.equal(nav.match(/aria-current="page"/g)?.length, 1, id);
    const targets = [...nav.matchAll(/href="([^"]+)"/g)].map(([, href]) => {
      assert.ok(href.startsWith(base + '/'), href);
      const [path, anchor] = href.split('#');
      const target = path.slice(base.length + 1, -1);
      if (anchor) assert.ok(page(target).includes(`id="${anchor}"`), href);
      return target;
    });
    assert.equal(targets.length, 2, id);
    return targets;
  }

  const references = new Set();
  for (const id of [...chapters, ...examples]) {
    const [other, ref] = related(id);
    assert.ok((chapters.includes(id) ? examples : chapters).includes(other), id);
    assert.ok(reference.includes(ref), ref);
    references.add(ref);
  }
  for (const ref of references) {
    const [chapter, example] = related(ref);
    assert.ok(chapters.includes(chapter) && examples.includes(example), ref);
  }
}
