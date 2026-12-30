// The site's old addresses, and the ways one could stop working without anything going red.
//
// The redirects are read back by running the page's own script against a stand-in `location`,
// not by matching its text: what matters is where a reader ends up.

import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { newAddress, redirectPage, standIn } from '../scripts/old-paths.mjs';
import { ROOT, SITE } from '../src/versions.mjs';

const script = join(dirname(fileURLToPath(import.meta.url)), '..', 'scripts/old-paths.mjs');

let failures = 0;
function check(name, condition, detail = '') {
  if (condition) return;
  failures++;
  console.error(`  ✗ ${name}${detail ? `\n      ${detail}` : ''}`);
}

/** Where a browser with scripting on goes from this page. */
function follow(html, { search = '', hash = '' } = {}) {
  const body = /<script>([\s\S]*?)<\/script>/.exec(html)?.[1];
  let to = null;
  new Function('location', body)({ search, hash, replace: (url) => (to = url) });
  return to;
}

console.log('an old address goes to the same page under the new root…');
{
  check('a page', newAddress('quickstart/index.html') === `${ROOT}/quickstart/`);
  check('the front page', newAddress('index.html') === `${ROOT}/`, newAddress('index.html'));
  check('a version', newAddress('v0.7/vaults/index.html') === `${ROOT}/v0.7/vaults/`);
  check('only a whole file name is an index', newAddress('a/reindex.html') === `${ROOT}/a/reindex.html`);

  const html = redirectPage(`${ROOT}/installation/`);
  check(
    'the query and the heading survive',
    follow(html, { search: '?q=1', hash: '#windows' }) === `${ROOT}/installation/?q=1#windows`,
    follow(html, { search: '?q=1', hash: '#windows' }),
  );
  check(
    'a reader without scripting is still sent there, and only that reader is',
    html.replace(/<noscript>.*?<\/noscript>/s, '').includes('http-equiv="refresh"') === false &&
      html.includes(`<noscript><meta http-equiv="refresh" content="0;url=${ROOT}/installation/"></noscript>`),
  );
  check(
    'a search engine is told the new address',
    html.includes(`<link rel="canonical" href="${SITE}${ROOT}/installation/">`),
  );
  const odd = redirectPage(`${ROOT}/a"</script>&/`);
  check('an address cannot end the script', follow(odd) === `${ROOT}/a"</script>&/`, follow(odd));
}

console.log('and over a tree laid out the way the workflow lays one out…');
{
  const site = mkdtempSync(join(tmpdir(), 'yidam-old-paths-'));
  const write = (rel, body) => {
    const p = join(site, ROOT, rel);
    mkdirSync(dirname(p), { recursive: true });
    writeFileSync(p, body);
  };
  const pages = [
    'index.html',
    'quickstart/index.html',
    'main/index.html',
    'main/404.html',
    'main/corpora/streamflow/index.html',
    'v0.7/quickstart/index.html',
  ];
  const copies = ['404.html', 'llms.txt', 'main/llms.txt', 'main/quality/coverage.json', 'diagrams/a.png'];
  const bundles = ['_astro/x.abc.css', 'main/_astro/y.def.js', 'v0.7/pagefind/pagefind.js'];
  for (const f of [...pages, ...copies, ...bundles]) write(f, `the file ${f}`);

  execFileSync('node', [script, '--site', site], { stdio: 'pipe' });
  const read = (rel) => (existsSync(join(site, rel)) ? readFileSync(join(site, rel), 'utf8') : '');

  for (const f of pages) {
    const to = read(f) && follow(read(f));
    check(`${f} is redirected`, to === newAddress(f), `goes to ${to}`);
  }
  for (const f of copies) check(`${f} is the file itself`, read(f) === `the file ${f}`, read(f));
  for (const f of bundles) {
    check(`${f} is left out`, standIn(f) === null && !existsSync(join(site, f)));
  }
  for (const f of [...pages, ...copies, ...bundles]) {
    check(`the site's own ${f} is untouched`, read(join(ROOT, f)) === `the file ${f}`);
  }

  const again = spawnSync('node', [script, '--site', site], { encoding: 'utf8' });
  check('it will not write over a file', again.status !== 0 && again.stderr.includes('already taken'));
  rmSync(site, { recursive: true, force: true });
}

console.log('and it refuses what it could only get wrong…');
{
  const site = mkdtempSync(join(tmpdir(), 'yidam-old-paths-'));
  mkdirSync(join(site, ROOT, ROOT), { recursive: true });
  const run = () => spawnSync('node', [script, '--site', site], { encoding: 'utf8' });
  check('a site with no pages', run().status !== 0 && run().stderr.includes('holds no pages'));
  writeFileSync(join(site, ROOT, ROOT, 'index.html'), 'a page called docs');
  check('a page whose old address is inside the new site', run().stderr.includes('already taken'));
  rmSync(site, { recursive: true, force: true });
}

if (failures > 0) {
  console.error(`\n${failures} old-address assertion(s) failed.`);
  process.exit(1);
}
console.log('\nall old-address assertions hold.');
