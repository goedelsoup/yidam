/**
 * Which corpus, and which binary answers for it.
 *
 * One resolution per process, memoised, because "which yidam" is a property of the checkout
 * the server was started in and not of a request. Re-resolving per request would let the
 * answer change under a reader mid-session — the editor disagreeing with itself, which is a
 * smaller version of the disagreement `binary.ts` exists to prevent.
 *
 * The root arrives through `YIDAM_ROOT`, set by `bin/yidam-edit.mjs` and read by the CLI under
 * the same name. `YIDAM_EDIT_ROOT`, its name before cli/v0.32.0, is read with a warning until
 * cli/v0.33.0 (#2247). It is a candidate
 * rather than a validated path: the rule for what counts as a corpus root is #549's and it
 * lives in the binary, so the first spawn is what refuses.
 */

import { realpathSync } from 'node:fs'
import { resolveBinary, type Resolution } from './binary.ts'

export interface Session {
  root: string
  binary: Resolution
}

let cached: Promise<Session> | null = null

export function session(): Promise<Session> {
  cached ??= resolve()
  return cached
}

/**
 * The root, with symlinks followed.
 *
 * The binary resolves from what it is handed — `--root` walks up from it, and a binary predating
 * the flag runs `git rev-parse --show-toplevel`, which returns a real path — so the argument
 * is canonicalised here, before either sees it. On macOS `/tmp` is a symlink to
 * `/private/tmp`, which is enough on its own: asking for `/tmp/corpus` and being told
 * `/private/tmp/corpus` is the same directory reported two ways, and comparing the strings
 * raises a mismatch warning about a corpus that is perfectly correct. A warning that cries
 * wolf is a warning people learn to scroll past, which costs more than not having it.
 *
 * Falls back to the given path when it does not resolve — a root that does not exist is the
 * binary's refusal to make, not this function's.
 */
function canonical(dir: string): string {
  try {
    return realpathSync(dir)
  } catch {
    return dir
  }
}

/** The name `YIDAM_ROOT` had here before cli/v0.32.0. */
const OLD_ROOT_NAME = 'YIDAM_EDIT_ROOT'

/**
 * The corpus asked for: `YIDAM_ROOT`, else the old name with a warning, else `cwd`.
 * A value that is blank after trimming is unset, as the CLI reads it.
 */
export function requestedRoot(
  root: string | undefined,
  oldRoot: string | undefined,
  cwd: string,
  warn: (message: string) => void,
): string {
  const set = (v: string | undefined) => (v !== undefined && v.trim() !== '' ? v.trim() : null)
  const current = set(root)
  if (current !== null) return current
  const old = set(oldRoot)
  if (old !== null) {
    warn(
      `warning: ${OLD_ROOT_NAME} is renamed YIDAM_ROOT, and cli/v0.33.0 stops reading ` +
        `${OLD_ROOT_NAME}. Set YIDAM_ROOT instead.`,
    )
    return old
  }
  return cwd
}

async function resolve(): Promise<Session> {
  const root = canonical(
    requestedRoot(process.env.YIDAM_ROOT, process.env.YIDAM_EDIT_ROOT, process.cwd(), (m) =>
      process.stderr.write(`${m}\n`),
    ),
  )
  // `configured` is empty: this surface has no settings store. The extension reads
  // `yidam.path` from the editor's configuration, and the equivalent here would be a flag
  // this design has deliberately not added — see `bin/args.mjs` on the two missing flags.
  const binary = await resolveBinary({ configured: '', workspace: root })
  return { root, binary }
}

/** Reset between tests. Not exported to the app. */
export function resetSessionForTests(): void {
  cached = null
}
