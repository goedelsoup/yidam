#!/usr/bin/env node
// The addresses this site had before it moved, each sent to the page that replaced it.
//
//   node scripts/old-paths.mjs --site <dir>
//
// The site was at `goedelsoup.github.io/yidam/`. Once Pages has a custom domain it redirects
// that host to the domain and keeps the rest of the path, so `/yidam/quickstart/` arrives as
// `/quickstart/`. The site is under `/docs`, and Pages has no redirect rules, so something has
// to be published at `/quickstart/`.
//
// It was then at `yidam.goedelsoup.io/docs/`. Pages serves one custom domain and does not redirect
// the one before it, so that host redirects from outside this repository, path unchanged. Its
// `/quickstart/` arrives here too.
//
// `--site` is the whole artifact, with the assembled site already in it at `docs/`. For every
// page there, this writes a small page at the same path outside `docs/` that goes to it.
//
// # Permanent, not transitional
//
// Released binaries print the old addresses, and so do published plugins, other people's links
// and the READMEs on crates.io. None of them can be edited.

import { copyFileSync, existsSync, mkdirSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

import { ROOT, SITE } from '../src/versions.mjs';

/** Every file under `dir`, relative, `/`-separated. */
function walk(dir, prefix = '') {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const rel = prefix ? `${prefix}/${entry.name}` : entry.name;
    return entry.isDirectory() ? walk(join(dir, entry.name), rel) : [rel];
  });
}

/**
 * What stands at a file's old path: `redirect`, `copy`, or nothing.
 *
 * Only a page can redirect. A program asking for `llms.txt` or the README badge's
 * `coverage.json`, or an `<img>` asking for a diagram, needs the file itself.
 *
 * The bundles are left out. Their names are hashes that change with each build, and only the
 * pages beside them ask for them.
 *
 * `404.html` at the top is a copy too: Pages serves that one file for every address it does not
 * have, and a redirect there would send every dead link to one page.
 */
export function standIn(rel) {
  if (rel === '404.html') return 'copy';
  if (rel.endsWith('.html')) return 'redirect';
  return rel.split('/').some((part) => part === '_astro' || part === 'pagefind') ? null : 'copy';
}

/** Where a file under `docs/` is served: `main/vaults/index.html` is `/docs/main/vaults/`. */
export function newAddress(rel) {
  return `${ROOT}/${rel.replace(/(^|\/)index\.html$/, '$1')}`;
}

const escapeHtml = (s) =>
  s.replaceAll('&', '&amp;').replaceAll('"', '&quot;').replaceAll('<', '&lt;');

/**
 * The page at an old address.
 *
 * The script carries the query and the fragment across, which a refresh drops: a link to
 * `/installation/#windows` has to land on that heading. The refresh is inside `<noscript>`
 * because the two would otherwise race, and the refresh can win.
 *
 * The target has no host. GitHub issues the domain's certificate some time after the domain is
 * set, and until then only `http:` works; a relative target stays on whichever the reader used.
 */
export function redirectPage(address) {
  const href = escapeHtml(address);
  const script = JSON.stringify(address).replaceAll('<', '\\u003c');
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>This page has moved</title>
<link rel="canonical" href="${SITE}${href}">
<script>location.replace(${script} + location.search + location.hash);</script>
<noscript><meta http-equiv="refresh" content="0;url=${href}"></noscript>
</head>
<body><p>This page has moved to <a href="${href}">${SITE}${href}</a>.</p></body>
</html>
`;
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const i = process.argv.indexOf('--site');
  const site = i > 0 ? process.argv[i + 1] : undefined;
  if (!site) {
    console.error('usage: old-paths.mjs --site <dir>');
    process.exit(2);
  }

  const docs = join(site, ROOT);
  const files = walk(docs);
  const wrote = { redirect: 0, copy: 0 };
  for (const rel of files) {
    const kind = standIn(rel);
    if (!kind) continue;
    const old = join(site, rel);
    // A page of the site called `docs` would have its old address inside the new site.
    if (`/${rel}`.startsWith(`${ROOT}/`) || existsSync(old)) {
      throw new Error(`the old address of ${ROOT}/${rel} is already taken by ${old}`);
    }
    mkdirSync(dirname(old), { recursive: true });
    if (kind === 'copy') copyFileSync(join(docs, rel), old);
    else writeFileSync(old, redirectPage(newAddress(rel)));
    wrote[kind]++;
  }

  if (wrote.redirect === 0) {
    throw new Error(`${docs} holds no pages, so every old address would be a 404`);
  }
  console.error(`old addresses: ${wrote.redirect} redirect(s), ${wrote.copy} file(s) copied`);
}
