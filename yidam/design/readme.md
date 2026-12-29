# yidam Design System

> What you commit to shapes you.

This design system serves yidam and the family of yidam-derived applications — living knowledge artifacts maintained collaboratively by humans and agents through git repositories.

**Sources consulted:** This design system was built entirely from the yidam design brief (provided as a text document). No external codebase, Figma file, or UI screenshots were available at time of authoring. All visual decisions are derived from the brief's aesthetic direction and vocabulary.

---

## What yidam is

A yidam-derived repository is a **living knowledge artifact** — a structured, evolving body of knowledge maintained collaboratively by humans and agents through a git repository. The repository's git history *is* the knowledge graph: every file is a node, every commit is an event, every markdown link is a directional edge.

The system encompasses several surfaces:
- **Bootstrap flow** — onboarding dialogue for new derived repositories
- **Corpus browser** — web interface for navigating the knowledge graph
- **Sangha resolution flow** — collective synthesis of individual positions
- **Domain computer** — connectors and calculators for domain-specific computation

---

## Design Philosophy

**Restraint over ornamentation.** Every element has a reason.

**Slow over fast.** The system values deliberateness, not velocity. Motion is not decorative.

**Legibility of history.** The graph's past is as important as its present state.

**Equality between participants.** The UI does not privilege one elector's view over another. Human and agent electors are visually equal.

**Honesty at the edges.** Uncertainty is labeled, not hidden. `[open]`, `[inference]`, `[verified]` are first-class visual states.

**Synthesis as a first-class act.** Edges and connections deserve the same visual weight as nodes.

---

## Content Fundamentals

**Register:** Serious, contemplative, precise. Neither clinical nor warm. The tone of a careful scholar.

**Voice:** Third person for system documentation. Direct address ("you") only in onboarding and confirmation flows.

**Technical vocabulary** is used exactly. "corpus", "node", "edge", "elector", "sangha" are proper terms, not metaphors. Never casually paraphrase them.

**Commit messages are testimony** — not changelogs. They name what changed in the world of knowledge, not what files were edited.

**Uncertainty is explicit.** Use "suggests", "may indicate", "according to [source]" — never overstate. The claim markers `[verified]`, `[inference]`, `[open]` are the system's epistemic vocabulary.

**No marketing language.** No superlatives, no hype, no calls to action.

**Sentence structure:** Plain, precise, complete. Favor specificity over brevity when both cannot coexist.

**Casing:** Sentence case everywhere, including navigation labels. ALL CAPS only for monospace commit hashes. Never title case except for proper nouns.

**Emoji:** Not used. Unicode typographic characters (→, ·, —, ×) are acceptable where semantically appropriate.

---

## Visual Foundations

### Colors

**Ink** is the primary neutral — a warm, slightly brown-tinted gray scale that evokes aged paper and careful ink. Use for text, borders, and most UI surfaces. See `tokens/colors.css`.

**Gold** (`--gold-500: #b88a00`) is the primary accent. Used sparingly and deliberately: primary buttons, active states, earned emphasis. It connotes value and permanence.

**Confluence** is the [yidam mark](assets/logo-mark.svg). Two paths meet in a lowercase y, with a commit at each end. The mark uses ink on light backgrounds and paper on dark backgrounds so it stays legible in a 16px tab.

Edit the geometry in [the generator](../../scripts/mark-generate.mjs) and run `mise run mark-generate` to update the lockups, docs, favicon and VS Code icons together. Run `bash scripts/mark-guard.sh` from the repository root to check the results.

**Rigpa blue** (`--rigpa-500: #2d6ac8`) signals settled understanding — resolved states, links, and the `rigpa/*` branch type. Cool, stable, trustworthy.

**Ma rose** (`--ma-500: #b857a4`) signals individual voice — `ma/*` branches, elector indicators, inquiry in progress. Warm, provisional, personal.

### Themes

The system ships four named accent themes applied via `data-theme` on `<html>` or any containing element. All themes share the ink neutral scale and the rigpa/ma supporting scales; only the primary accent and its derived semantic tokens change.

| Theme | Deity | Accent scale | Character |
|-------|-------|--------------|-----------| 
| `sid` | Siddharta | gold | warm, deliberate, earned — the default |
| `tara` | Green Tara | jade | emerald, compassionate, open |
| `kal` | Mahakala | crimson | deep red, protective, wrathful |
| `manny` | Manjushri | saffron | orange-amber, incisive, illuminating |

Usage: add `data-theme="tara"` (or `kal`, `manny`) to `<html>`. The `sid` theme is the `:root` fallback; the attribute is not required for sid. The attribute may also be scoped to a sub-tree, which is useful for comparing themes within a single view.

Tokens that change per theme: `--surface-accent`, `--surface-base` (kal only), `--text-accent`, `--text-link`, `--text-link-hover`, `--border-focus`, `--border-accent`, `--action-bg/hover/active`, `--action-fg`, and all `--phase-*` tokens. All other semantic tokens inherit unchanged from `:root`.

**Claim state colors** are reserved strictly for epistemic markers:
- Verified: muted forest green
- Inference: warm amber
- Open: slate blue

### Dark

The dark set re-colours every semantic and border-alias token; no token is renamed, so a component that spends the semantic tokens needs no edit. It applies two ways:

- **Following the reader.** Under `@media (prefers-color-scheme: dark)`, on a page whose `<html>` carries no `data-theme`.
- **Forced.** `data-theme="dark"` on `<html>` or any containing element, whatever the reader's system says. `data-theme="light"` on `<html>` keeps the light set. Starlight sets one of the two on the docs site, so its toggle drives the docs pages.

The named accent themes (`sid`, `tara`, `kal`, `manny`) are light themes. On `<html>`, choosing one opts out of the dark set rather than combining with it. Light is not a block of its own, so `data-theme="light"` or a named theme on a sub-tree inside a dark page does not restore the light set there; only `data-theme="dark"` works on a sub-tree.

The set is written twice in `tokens/semantic.css` and `tokens/borders.css`, once per route. `cli/tests/gates/design_tokens.rs` fails if the two copies differ or if a colour token at `:root` has no dark value.

A component that pairs a raw primitive (`--ink-100`, `--gold-50`) with a semantic token does not follow the set, because primitives do not change. Pair semantic tokens with semantic tokens. `cli/tests/gates/primitive_colours.rs` fails on a primitive colour token read in `components/` or in the exported page's `assets/web/`, or in the docs site's `web/docs/src/styles/` outside its two theme blocks, beyond its short, reasoned exception list. The guideline previews are not scanned. The `--tone-gold-*`, `--tone-rigpa-*` and `--tone-ma-*` tokens are the brand-hue chip colours for that reason; unlike `--phase-*` they do not follow the accent theme.

Measured contrast in the dark set (WCAG 2.x relative luminance, lowest across `--surface-base`, `--surface-raised` and `--surface-overlay` where a row names "surfaces"):

| Foreground | Background | Needs | Dark |
|---|---|---|---|
| `--text-primary` | surfaces | 4.5 | 12.96 |
| `--text-secondary` | surfaces | 4.5 | 9.35 |
| `--text-tertiary` | surfaces | 4.5 | 6.75 |
| `--text-accent` | surfaces | 4.5 | 8.18 |
| `--text-link` | surfaces | 4.5 | 6.20 |
| `--text-link-hover` | surfaces | 4.5 | 8.89 |
| `--danger-text` | surfaces | 4.5 | 5.98 |
| `--action-ghost-fg` | surfaces, ghost hover and active | 4.5 | 6.97 |
| `--text-accent` | `--surface-accent` | 4.5 | 9.34 |
| `--text-inverse` | `--surface-inverse` | 4.5 | 16.14 |
| `--action-fg` | `--action-bg`, hover, active | 4.5 | 4.75 |
| `--danger-fg` | `--danger-bg`, hover, active | 4.5 | 5.34 |
| `--status-*-fg` | `--status-*-bg` | 4.5 | 8.77 |
| `--run-*-fg` | `--run-*-bg`, base, raised | 4.5 | 6.75 |
| `--run-*-fill` | `--surface-raised` | 3.0 | 3.39 |
| `--phase-*-fg` | `--phase-*-bg` | 4.5 | 11.22 |
| `--tone-*-fg` | `--tone-*-bg` | 4.5 | 11.22 |
| `--border-focus` | base, raised | 3.0 | 7.83 |
| `--border-strong`, `--border-ui-strong` | base, raised | 3.0 | 3.61 |

`--text-disabled` is exempt from the contrast minimum and measures 1.93 to 2.60.

**Reduced motion.** Under `@media (prefers-reduced-motion: reduce)`, `tokens/motion.css` sets every `--duration-*` to `0ms`. The `--transition-*` tokens are built from them, so they collapse too. A component stops animating only if it asks for a token; a hand-written `120ms` keeps moving. `design_tokens.rs` fails on a duration spelled in a component.

### Typography

Four families, each carrying meaning:
- **Cormorant Garamond** — display headings and titles. Scholarly and elegant. Use at 24px+ with generous line-height, which is also why it is not the wordmark: at 22px tall it holds 37.5% of its ink above half opacity against Spectral's 47.0%.
- **Spectral** — body prose, node content, long-form text, and the wordmark. Highly readable serif. Use at 14–18px.
- **DM Sans** — UI labels, controls, navigation, metadata. Clean and neutral. Use at 11–16px.
- **IBM Plex Mono** — node paths, branch refs, commit hashes, code. Precise and technical. Use at 11–14px.

> **Fonts are vendored.** All four families ship as woff2 files under `tokens/fonts/`, from Fontsource 5.3.0, in the latin and latin-ext subsets. `tokens/fonts.css` declares one `@font-face` per file, so nothing that loads the system requests a font host. Each family is under the SIL Open Font License 1.1, and its `LICENSE` sits beside its files and must travel with them. DM Sans is the static cut, without the optical-size axis. To add a weight, vendor its two subset files and add their rules.

### Spacing

4px base unit. Layouts should breathe — prefer `--space-6` and above for component gaps. Tight spacing (`--space-1` to `--space-2`) only for within-element micro-gaps.

### Backgrounds

- **Page base:** `--surface-base` (`--ink-0: #faf8f4`) — warm near-white, parchment-like
- **Raised surfaces:** pure white (`#ffffff`) with `--shadow-xs` or `--shadow-sm`
- **Recessed/overlay:** `--surface-overlay` (`--ink-50`)
- **No full-bleed images, no gradients, no textures.** The corpus's content is the visual.

### Borders & Radius

1px borders in `--border-ui` (ink-200). Radii are deliberately small:
- Inline elements (badges, markers): `--radius-sm` (3px)
- Controls (inputs, buttons): `--radius-md` (4px) to `--radius-lg` (6px)
- Cards and panels: `--radius-lg` (6px) to `--radius-xl` (8px)
- No fully-rounded cards; the system favors precision over softness.

### Shadows

Minimal. Most surfaces need no shadow. Cards: `--shadow-xs`. Panels: `--shadow-sm`. Modals: `--shadow-lg`. Never use shadows for decoration.

### Motion

Slow and deliberate. Standard transitions: `var(--duration-base)` (200ms) with `var(--ease-standard)`. Entry animations: `var(--duration-slow)` (350ms) with `var(--ease-decelerate)`. No infinite loops. No bounce. Motion should feel like turning a page.

### Hover and press states

- **Ghost/subtle buttons:** background fills to `--ink-50` on hover, `--ink-100` on press
- **Primary (gold) buttons:** background lightens to `--gold-400` on hover
- **Links:** color deepens (rigpa-700) — no underline on hover unless inline text link
- **Cards (interactive):** border color strengthens from `--border-ui` to `--border-strong` (`--ink-300` in light); no transform/lift

### Cards

White background, `--border-ui` border (1px), `--radius-xl` (8px), `--shadow-xs`. Padding: `--space-inset-lg`. No colored left-border accent. No heavy shadow.

### Iconography

See **Iconography** section below.

---

## Iconography

**Icon library:** [Lucide Icons](https://lucide.dev/) via CDN. Stroke icons, 1.5px stroke-width, 16px and 20px sizes. No filled icons.

**Usage in HTML:**
```html
<script src="https://unpkg.com/lucide@latest/dist/umd/lucide.min.js"></script>
<!-- then: -->
<i data-lucide="circle" style="width:16px;height:16px;stroke-width:1.5"></i>
<script>lucide.createIcons();</script>
```

**Key icons used in yidam:**

| Intent | Lucide name |
|--------|-------------|
| Corpus node | `file-text` |
| Open question | `help-circle` |
| Edge / link | `arrow-right` |
| Branch | `git-branch` |
| Graph view | `network` |
| Merge / synthesis | `git-merge` |
| Verified | `check-circle` |
| Inference | `arrow-up-right` |
| Search | `search` |
| Elector / agent | `user` / `bot` |
| Phase: Investigation | `compass` |
| Phase: Extraction | `download` |
| Phase: Synthesis | `layers` |
| Phase: Assessment | `scale` |

> ⚠ **Substitution notice:** No custom icon set exists in the yidam codebase at time of authoring. Lucide was chosen for its stroke-weight consistency and sparse aesthetic. If yidam develops a custom icon set, replace CDN references and update this section.

No emoji used anywhere in the system.

---

## File Structure

```
index.js                ← the entry point importers use — every component, re-exported
styles.css              ← global entry point (imports only)
tokens.css              ← the token bundle a consumer imports; its @import order is the load order
tokens/                 ← design tokens
  colors.css
  typography.css
  spacing.css
  borders.css
  shadows.css
  motion.css
  semantic.css
  fonts.css             ← @font-face rules for the files below
  fonts/                ← vendored woff2, one directory per family, each with its LICENSE
    cormorant-garamond/
    spectral/
    dm-sans/
    ibm-plex-mono/
assets/                 ← generated; run `mise run mark-generate`, never hand-edit
  logo.svg              ← full lockup (mark + wordmark)
  logo-dark.svg         ← the same, for a dark ground
  logo-mark.svg         ← mark only
  logo-mark-dark.svg    ← mark only, for a dark ground
  wordmark.svg          ← outlined text only
  wordmark-dark.svg     ← the same, for a dark ground
guidelines/             ← foundation specimen cards (@dsCard)
components/
  core/                 ← Button, Badge, Tag, Card, Avatar
  forms/                ← Input, Textarea, Select, Checkbox, Radio, Switch
  navigation/           ← Tabs, Breadcrumb, Tooltip
  feedback/             ← Dialog, Toast
  knowledge/            ← ClaimMarker, NodeCard, PhaseTag, BranchRef
  measurement/          ← StatusMeter, CoverageBar
ui_kits/
  web-agent/DESIGN.md   ← the design contract for `export --format web`
```

---

## Component Index

| Component | Group | Description |
|-----------|-------|-------------|
| Button | core | Primary, ghost, subtle, danger variants |
| Badge | core | Small semantic label; claim-state variants |
| Tag | core | Removable label chip |
| Card | core | Content container with optional hover |
| Avatar | core | Elector/agent avatar with initials |
| Input | forms | Text input with label + error |
| Textarea | forms | Multi-line input |
| Select | forms | Dropdown select |
| Checkbox | forms | Labeled checkbox |
| Radio | forms | Labeled radio button |
| Switch | forms | Toggle switch |
| Tabs | navigation | Tabbed navigation |
| Breadcrumb | navigation | Hierarchical path |
| Tooltip | navigation | Hover hint |
| Dialog | feedback | Modal dialog |
| Toast | feedback | Transient notification |
| ClaimMarker | knowledge | [verified] / [inference] / [open] inline marker |
| NodeCard | knowledge | Corpus node summary card |
| PhaseTag | knowledge | Phase type indicator |
| BranchRef | knowledge | ma/* and rigpa/* branch reference |
| StatusMeter | measurement | A test run as a bar — asserted / failed / skipped |
| CoverageBar | measurement | Line coverage with a third state: unmeasured |

**Component previews live in the Design System artifact, not in this tree.** The system was
first synced from claude.ai/design, which committed a browser bundle, a manifest and previews
that rendered out of the bundle. The bundle carried source hashes nothing here could
reproduce, so it kept every colour literal #519 replaced in the sources. Since #520 the sync
runs the other way: these files are the only source, and the claude.ai Design System
artifact ([claude.ai/artifact/HnyAyhDWgAFRTeVx6f2CPr](https://claude.ai/artifact/HnyAyhDWgAFRTeVx6f2CPr)) is generated from them, read-only and code-synced.
`design_system.rs` fails if design-tool output lands back here.

### Re-syncing the artifact

After a change here lands on `main`, rebuild the artifact from it:

1. Read `project/design-system.json` from the artifact and save it, for example to
   `/tmp/live-index.json`. It holds the logo records, which point at uploaded blobs that
   nothing here can recreate.
2. `mise run design-sync /tmp/ds --index /tmp/live-index.json`. This runs
   `scripts/design-sync.mjs`, which writes the artifact's `project/` tree to `/tmp/ds`:
   tokens, fonts, the component bundle, a preview and README per component, and the index
   with only `lastChange` rewritten. It then renders every preview against the bundle and
   exits non-zero if one throws. It needs `npm ci` in `yidam/editors/web`, for React.
3. Publish `/tmp/ds/project` to the artifact with the claude.ai artifact tools, for example
   from Claude Code: `publish_files` in `patch` mode, `project/design-system.json` last. The
   script does not publish, because nothing in this repository holds a claude.ai credential.

`meta.source` in `tokens.json` records the commit the tree was built from, so build from a
clean checkout of `main`. The script warns when `yidam/design` has uncommitted changes.

---

## Importing

```js
import { StatusMeter, CoverageBar } from '../path/to/yidam/design/index.js';
```

`index.js` is the door, and `_adherence.oxlintrc.json` forbids reaching past it into
`components/<group>/`. Both halves are recent: the rule had been in the config since it was
written and there was no `index.js` to point at, and the rule was disabled everywhere by an
`overrides` block besides. The quality pages (#467) are the system's first consumer.

A third half, and the last one that mattered: the task ran that config over `yidam/design` only,
so the rule against reaching in could not fire on any code in a position to reach. #611 pointed
it at the repository. A deep import from a consumer is now an error where it is written, in any
of `ts`, `tsx`, `js`, `jsx`, `mjs` or `astro`.

Tokens come separately and are plain CSS:

```css
@import "../path/to/yidam/design/tokens.css";
```

---

## UI Kit Index

| Kit | Path | Description |
|-----|------|-------------|
| Web agent | `ui_kits/web-agent/` | Design contract for the page `export --format web` writes |
