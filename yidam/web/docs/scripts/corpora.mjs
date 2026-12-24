#!/usr/bin/env node
// Every example corpus, published as the page `yidam export --format web` writes (#2099).
//
//   node scripts/corpora.mjs --out <dir> [--yidam <binary>]
//
// The exporter is compiled into the binary, so the binary given here has to be built from
// this tree: a released one renders the page as that release had it. `--yidam` defaults to
// `$YIDAM_BIN`, then the workspace's own `target/debug/yidam`.
//
// Run after `astro build`, which empties its output directory, with `--out dist/corpora`.
//
// # What is written
//
//   <dir>/<name>/index.html, web.config.json, bundle.yiz   one per example
//   <dir>/assets/                                          one copy, shared by all of them
//
// `<name>/` is the page's address and other pages link to it, so it is the example's
// directory name and nothing else.
//
// Each export carries its own `assets/`, most of a megabyte of it fonts, so that a page a
// reader exports opens from disk on its own. Published side by side they are identical, so
// they are kept once and each page is pointed one directory up. The exporter is not asked to
// do anything different, and this refuses if two exports ever disagree about an asset.
//
// A failure anywhere is an exit status: a site published without a page its links name is
// the outcome this exists to prevent.

import { execFileSync } from 'node:child_process';
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, '../../../..');

/** The two references a page makes to its own assets, and what each becomes when shared. */
const REFERENCES = [
  ['href="assets/main.css"', 'href="../assets/main.css"'],
  ['src="assets/main.js"', 'src="../assets/main.js"'],
];

/** The examples: every directory under `examples/` that holds a corpus. */
export function examples(dir = join(repo, 'examples')) {
  return readdirSync(dir, { withFileTypes: true })
    .filter((e) => e.isDirectory() && existsSync(join(dir, e.name, '.yidam')))
    .map((e) => e.name)
    .sort();
}

/** Every file under `dir`, relative and sorted. */
function files(dir, prefix = '') {
  return readdirSync(join(dir, prefix), { withFileTypes: true })
    .flatMap((e) => {
      const rel = prefix ? `${prefix}/${e.name}` : e.name;
      return e.isDirectory() ? files(dir, rel) : [rel];
    })
    .sort();
}

/**
 * Move `page`'s `assets/` to `shared`, or check it matches what is already there, and point
 * the page at it.
 */
export function share(page, shared) {
  const own = join(page, 'assets');
  if (!existsSync(shared)) {
    renameSync(own, shared);
  } else {
    const [mine, theirs] = [files(own), files(shared)];
    const differs =
      mine.join('\n') !== theirs.join('\n') ||
      mine.some((f) => !readFileSync(join(own, f)).equals(readFileSync(join(shared, f))));
    if (differs) {
      throw new Error(`${page} carries different assets from the other pages, so they cannot be shared`);
    }
    rmSync(own, { recursive: true });
  }

  const at = join(page, 'index.html');
  let html = readFileSync(at, 'utf8');
  for (const [from, to] of REFERENCES) {
    const parts = html.split(from);
    if (parts.length !== 2) {
      throw new Error(`${at} holds \`${from}\` ${parts.length - 1} times, not once`);
    }
    html = parts.join(to);
  }
  writeFileSync(at, html);
}

/**
 * Write each example into a repository of its own and export it.
 *
 * `yidam init --example` commits a corpus the way the walkthrough gate does, so the page is
 * of the corpus the walkthroughs describe. All of them are written before any is exported,
 * and side by side, because an example reads another by `path = "../<name>"`.
 */
function render(yidam, out) {
  const names = examples();
  if (names.length === 0) throw new Error(`no example corpus under ${join(repo, 'examples')}`);

  const work = mkdtempSync(join(tmpdir(), 'yidam-corpora-'));
  // Nobody's git configuration: a runner has no identity, and a developer may sign commits.
  const env = {
    ...process.env,
    GIT_CONFIG_GLOBAL: '/dev/null',
    GIT_CONFIG_NOSYSTEM: '1',
    GIT_AUTHOR_NAME: 'yidam docs',
    GIT_AUTHOR_EMAIL: 'docs@yidam.invalid',
    GIT_COMMITTER_NAME: 'yidam docs',
    GIT_COMMITTER_EMAIL: 'docs@yidam.invalid',
  };
  const run = (cwd, program, args) =>
    execFileSync(program, args, { cwd, env, stdio: ['ignore', 'ignore', 'inherit'] });

  try {
    for (const name of names) {
      const root = join(work, name);
      mkdirSync(root);
      run(root, 'git', ['init', '-q']);
      run(root, yidam, ['init', '--example', name]);
    }

    rmSync(out, { recursive: true, force: true });
    mkdirSync(out, { recursive: true });
    for (const name of names) {
      const page = join(out, name);
      run(join(work, name), yidam, ['export', '--format', 'web', '--out', page]);
      share(page, join(out, 'assets'));
      console.log(`rendered ${name}`);
    }
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
  console.log(`${names.length} corpus page(s) in ${out}`);
}

function option(name) {
  const i = process.argv.indexOf(`--${name}`);
  return i < 0 ? undefined : process.argv[i + 1];
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const out = option('out');
  if (!out) {
    console.error('usage: corpora.mjs --out <dir> [--yidam <binary>]');
    process.exit(2);
  }
  const yidam = resolve(
    option('yidam') ?? process.env.YIDAM_BIN ?? join(repo, 'yidam/cli/target/debug/yidam'),
  );
  if (!existsSync(yidam)) {
    console.error(
      `no yidam at ${yidam}. Build this tree's:\n  cargo build --manifest-path yidam/cli/Cargo.toml`,
    );
    process.exit(2);
  }
  render(yidam, resolve(out));
}
