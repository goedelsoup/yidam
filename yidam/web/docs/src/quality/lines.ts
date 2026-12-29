import { readFileSync } from 'node:fs';

// llvm-cov emits one LF (instrumented lines) and LH (lines hit) per source.
// Count lines across files, not the mean of per-file percentages.
export function lineCoverage() {
  const path = process.env.YIDAM_FULL_LCOV;
  if (!path) return null;
  let hit = 0;
  let total = 0;
  for (const record of readFileSync(path, 'utf8').split('end_of_record')) {
    if (!record.trim()) continue;
    const found = record.match(/^LF:(\d+)$/m);
    const covered = record.match(/^LH:(\d+)$/m);
    if (!found || !covered || Number(covered[1]) > Number(found[1])) return null;
    total += Number(found[1]);
    hit += Number(covered[1]);
  }
  if (!total) return null;
  return { hit, total, percent: (100 * hit / total).toFixed(1) + '%' };
}
