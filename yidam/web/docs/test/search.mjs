// Pagefind hands back excerpts with angle brackets escaped and matches wrapped in <mark>.
// The page inserts them as text, so a placeholder such as <command> must arrive decoded.
import assert from 'node:assert/strict';
import { excerptParts } from '../src/search.ts';

// Odd positions are the highlighted matches.
assert.deepEqual(
  excerptParts('yidam <mark>&lt;command&gt;</mark> --help'),
  ['yidam ', '<command>', ' --help'],
);
// A literal <mark> in the docs is text, never a highlight.
assert.deepEqual(excerptParts('the &lt;mark&gt; tag'), ['the <mark> tag']);
