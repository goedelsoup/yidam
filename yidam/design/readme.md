# yidam design system

This bundle combines shared RigpAI components with yidam’s themes, claim markers and knowledge components.
The docs site and exported web pages use its CSS. React consumers import components from `index.js`.

Make changes in [rigpai/design](https://github.com/rigpai/design). After a release, run
`mise run design-update <version>` in the yidam repository to refresh the bundle, icons and lockfile together.

## Using the bundle

Import the tokens once in your stylesheet. Adjust the path to the bundle from your file.

```css
@import "../yidam/design/tokens.css";
```

Import components through the public entry point. The consumer supplies React.

```js
import { CoverageBar, Sparkline, StatusMeter } from '../yidam/design/index.js';
```

See the [component index](#component-index) for the available exports. Each component has a
`.d.ts` file for its props and a `.prompt.md` usage note beside its source.

## Design and writing guidelines

- Give human and agent electors equal visual weight. Show how nodes connect and how their history changes.
- Use the terms *corpus*, *node*, *edge*, *elector* and *sangha* consistently.
- Mark claims as `[verified]`, `[inference]` or `[open]`. Keep claim states distinct from test outcomes.
- Use third person in documentation and direct address in onboarding and confirmation flows.
- Use sentence case for headings and navigation. Write plain, precise sentences and avoid promotional language and emoji.

## Visual foundations

### Colours

Use the warm ink scale for surfaces, text and borders. Gold is the default accent for primary actions
and active states. Rigpa blue signals settled understanding and identifies `rigpa/*` branches.
Ma rose identifies individual voices and `ma/*` branches. See the [palette](tokens/colors.css).

### Logo

**Cuttings** is the official [yidam logo](assets/logo.svg). The pine [shoot](assets/logo-mark.svg) forms a lowercase **y**.
Use the full logo at 24 px high or larger. For a symbol at 16–20 px use [the small mark](assets/logo-mark-small.svg).
Use the `-dark.svg` variants on dark surfaces. The [favicon](assets/favicon.svg) follows the system theme.
The custom serif [wordmark](assets/wordmark.svg) consists of paths and needs no font.

In [rigpai/design](https://github.com/rigpai/design), edit the geometry in `scripts/mark-generate.mjs` and run `mise run mark-generate` to update the lockups, docs, favicon and VS Code icons together. `mise run check` checks the results.

### Themes

Set `data-theme` on `<html>` to choose a theme. Omit it to follow the reader’s system preference.

| Theme | Accent | Surfaces |
| --- | --- | --- |
| `light` or `sid` | Gold | Warm light backgrounds |
| `tara` | Jade | Warm light backgrounds |
| `kal` | Crimson | Tinted base and overlay |
| `manny` | Saffron | Warm light backgrounds |
| `dark` | Gold | Dark backgrounds |

The named accents change primary buttons, links, focus and accent borders, and phase colours.
Gold, rigpa and ma chips keep their own hues. Reserve verified, inference and open colours for claim markers.

### Dark mode

A dark system preference applies only when the root has no `data-theme`. A nested
`data-theme="dark"` switches a section to dark mode. To return to light mode, set the theme
on `<html>`. A nested light theme inherits the surrounding surfaces and cannot reset the full palette.

Use semantic roles such as `--text-primary` and `--surface-raised` together so both colours follow the theme.
[semantic.css](tokens/semantic.css) defines the themed roles, including `--border-accent` and `--border-focus`.
[borders.css](tokens/borders.css) defines border sizes, radii and the subtle, default and strong border aliases.
Both files cover automatic and explicit dark mode. The token tests compare the two routes.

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

### Typography

Use Cormorant Garamond for display headings, Spectral for prose, DM Sans for controls and labels,
and IBM Plex Mono for paths, branch names, commit hashes and code.

Use `ds-title` for a page title and `ds-heading` for a section. At the default text size, page titles
scale from 36 to 60 px. Section headings and node titles use 24 px semibold Cormorant Garamond.
Node excerpts use 16 px Spectral with a 60ch measure and a three-line limit. Use `ClaimMarker` for both
inline claims and summaries so the same brackets and colours carry through the corpus.

> **Fonts are vendored.** All four families ship as woff2 files under `tokens/fonts/`, from Fontsource 5.3.0, in the latin and latin-ext subsets. `tokens/fonts.css` declares one `@font-face` per file, so nothing that loads the system requests a font host. Each family is under the SIL Open Font License 1.1, and its `LICENSE` sits beside its files and must travel with them. DM Sans is the static cut, without the optical-size axis. To add a weight, vendor its two subset files and add their rules.

### Layout and interaction

See the bundled specimens for [spacing](guidelines/spacing.card.html), [type sizes](guidelines/type-scale.card.html)
and [motion](guidelines/motion.card.html). Use the duration tokens so reduced motion can set them to zero.

- Use `ds-stack` for vertical groups and `ds-row` for actions and references that can wrap.
  Use `ds-grid` for related fields or neighbouring nodes. Node cards align their edge counts along the bottom.
- Medium buttons, inputs and selects share a 2.5rem minimum height. Keep labels and hints close to the field
  with `--field-gap` and leave `--stack-gap` between fields.
- Use `--surface-base` for the page, `--surface-raised` for cards and `--surface-overlay` for recessed areas.
- A default `Card` uses `--radius-xl` (8 px), `--shadow-xs` and a 1 px `--border-ui` border.
  Interactive cards switch to `--border-strong` on hover.
- Hover, press and tooltip visibility work in static HTML through `tokens.css`. React callbacks still need JavaScript.
- Primary buttons use `--action-bg`, `--action-bg-hover` and `--action-bg-active`.
  Ghost and subtle buttons share the ghost hover and active backgrounds.
- Reserve `--danger-*` for irreversible actions. Use `--field-error-text` for validation errors.

## Iconography

Bundle any [Lucide](https://lucide.dev/) icons with the consuming application. Use icons at 16 or 20 px with a 1.5 px stroke.
Decorative icons beside visible labels can be hidden from assistive technology.
Give an icon-only control an accessible name.

```html
<button type="button">
  <svg aria-hidden="true" width="16" height="16" viewBox="0 0 24 24"
       fill="none" stroke="currentColor" stroke-width="1.5">
    <circle cx="11" cy="11" r="7"></circle>
    <path d="m16 16 5 5"></path>
  </svg>
  Search
</button>
```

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

## Bundle files

```text
index.js                ← the entry point importers use — every component, re-exported
styles.css              ← shared token imports and component interaction styles
tokens.css              ← the token bundle a consumer imports; its @import order is the load order
tokens.json             ← resolved token values by theme, generated from CSS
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
  logo-mark-small.svg   ← symbol at 16–20 px
  logo-mark-small-dark.svg ← small symbol on dark surfaces
  favicon.svg           ← theme-aware tab icon
  wordmark.svg          ← outlined text only
  wordmark-dark.svg     ← the same, for a dark ground
guidelines/             ← foundation specimen cards (@dsCard)
components/
  core/                 ← Button, Badge, Tag, Card, Avatar
  forms/                ← Input, Textarea, Select, Checkbox, Radio, Switch
  navigation/           ← Tabs, Breadcrumb, Tooltip
  feedback/             ← Dialog, Toast
  knowledge/            ← ClaimMarker, NodeCard, PhaseTag, BranchRef
  measurement/          ← StatusMeter, CoverageBar, Sparkline
ui_kits/
  web-agent/DESIGN.md   ← the design contract for `export --format web`
```

---

## Component index

| Component | Group | Description |
|-----------|-------|-------------|
| Button | core | Primary, ghost, subtle, danger variants |
| Badge | core | Small semantic label; claim-state variants |
| Tag | core | Removable label chip |
| Card | core | Content container with optional hover |
| Avatar | core | Elector/agent avatar with initials |
| EvidenceAnswer | core | A writer’s response in their own words |
| EvidenceFinding | core | A reported finding with an optional check identifier |
| EvidenceQuote | core | A verbatim passage with preserved whitespace |
| EvidenceRefusal | core | A quoted refusal with optional attribution |
| EvidenceSource | core | Source attribution with optional surrounding text |
| FactList | core | Labelled facts and values in a description list |
| StandingMarker | core | Compact standing supplied by the caller |
| MatchText | core | Mark literal matches in a field without changing the record |
| PassagePicker | core | Compare passages and choose one with the keyboard or pointer |
| SearchResults | core | Waiting, count, empty and retry states |
| SearchField | forms | Filter locally or submit an explicit query |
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
| BranchRef | knowledge | `ma/*` and `rigpa/*` branch reference |
| StatusMeter | measurement | A test run as a bar — asserted / failed / skipped |
| CoverageBar | measurement | Line coverage, including the unmeasured state |
| Sparkline | measurement | Shows a trend and the latest value. A trend needs at least two records. |

Keep `ClaimMarker` in running node prose for bracketed standing and optional annotation.
In a fact list or beside an attributed passage, use `StandingMarker` with the standing supplied
by the report. Both use the same `--status-*` colours. A missing standing is distinct from `open`.
Use `EvidenceQuote` for the exact span and `EvidenceSource` for its locator and surrounding words.

## Previews and web export

The [Design System artifact](https://claude.ai/artifact/HnyAyhDWgAFRTeVx6f2CPr) shows component previews.
The [design repository](https://github.com/rigpai/design#the-claudeai-artifact) explains how to refresh it.

For pages generated by `yidam export --format web`, see the [web agent design contract](ui_kits/web-agent/DESIGN.md).

## Filtering nodes

The corpus preview uses a small `SearchField` to filter related nodes by title, path and excerpt.
`SearchResults` announces the count or offers **Clear filter** to return to the field.
Node cards highlight matches in place and retain their inline markers. The evidence summary
stays visible. Use `PassagePicker` only when the reader needs to choose
specific words from a result.
