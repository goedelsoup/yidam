/**
 * Links into `upgrading/` that name a note which has moved.
 *
 * `scripts/trim-upgrade-notes.py` moves old releases from `docs/upgrading.md` to the pages for
 * their ranges (#2784). A browser never sends a fragment to the server, so no redirect file can
 * send `upgrading/#cliv0170` to the page that now has it. The page does it itself, from the
 * headings each range page was built with, so the list cannot name a heading that is not there.
 */
export const MAIN_ID = 'upgrading';
export const isRangePage = (id: string) => /^upgrading-\d+-\d+-to-\d+-\d+$/.test(id);

/** The script `upgrading/` carries, given every built page's heading anchors. */
export function movedNotes(headings: Map<string, string[]>): string {
  // A heading on both pages stays here: the newest release is what a link to it finds first.
  const here = new Set(headings.get(MAIN_ID));
  const moved = [...headings]
    .filter(([id]) => isRangePage(id))
    .sort(([a], [b]) => (a < b ? -1 : 1))
    .map(([id, slugs]) => [id, slugs.filter((slug) => !here.has(slug))]);
  const data = JSON.stringify(Object.fromEntries(moved)).replaceAll('<', '\\u003c');
  return `<script>(() => {
  const slug = decodeURIComponent(location.hash.slice(1));
  for (const [page, slugs] of Object.entries(${data})) {
    if (slugs.includes(slug)) return location.replace('../' + page + '/' + location.search + location.hash);
  }
})();</script>`;
}
