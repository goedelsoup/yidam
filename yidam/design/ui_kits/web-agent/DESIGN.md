# Web agent — offline browser agent UI

Design specification for the static, offline-capable browser agent produced by
`yidam export --format web` (goedelsoup/yidam#39, goedelsoup/yidam#40). A single page carries the corpus as the
CLI read it, takes the vector index from the `.yiz` bundle beside it when asked,
embeds queries in-browser (transformers.js), searches the packed vector index,
and — when WebGPU is available — drives a WebLLM model for RAG-grounded
generation over the retrieved nodes.

The reference implementation lives in `yidam/cli/assets/web/` and is emitted
by the exporter; this document is the contract it follows. The sibling
prototype `../corpus/index.html` establishes the visual language this design
extends (sidebar-free here: the agent is a focused search surface, not the
full repo browser).

---

## Layout grid

Desktop-first, 1280px+ viewport. A single 3-region column layout — no sidebar
navigation; search is the navigation.

```
┌──────────────────────────────────────────────────────────────┐
│ header      logo · domain name · provenance line             │ 56px
├──────────────────────────────────────┬───────────────────────┤
│                                      │                       │
│ main column (flex 1, max 720px,      │ right panel (400px,   │
│ centered when panel closed)          │ slides in/out)        │
│                                      │                       │
│   search bar                         │   node detail         │
│   result cards                       │   — or —              │
│                                      │   chat thread         │
│                                      │                       │
├──────────────────────────────────────┴───────────────────────┤
│ status bar  domain · nodes · index model · webllm status     │ 32px
└──────────────────────────────────────────────────────────────┘
```

- Main column: `max-width: 720px`, `margin-inline: auto`, gutter `--space-8`.
- Right panel: fixed `400px`, `border-left: 1px solid var(--border-ui)`,
  slides with `--motion-slow` (deliberateness over snappiness).
- Below 1024px the right panel overlays instead of docking. Mobile is
  explicitly out of scope; nothing may *break* below 768px, but no layout
  effort is spent there. The overlay covers a phone's whole width, so the panel's
  "close" button is always shown.

## The states

### 1 and 2 · Retired

The page used to start empty, with a drop target for a bundle, and then list the
stages of loading one. The corpus is now in the page (goedelsoup/yidam#2659), so it opens in
state 3, from a server or from disk. The other states keep their numbers.

### 3 · Ready / search

Primary state. Search bar at the top of the main column (full width, 44px,
`--surface-raised`, focus ring `--border-focus`). Under it, result cards
(component below). Before the first query, the card area shows the corpus at
a glance: class chips with counts, the open-question count as an `[open]`
badge, and then the corpus itself — a disclosure group per class and one for the
catalog, each entry a link with its claim markers. Up to 150 entries the groups
start open. When the bundle carries an index, a ghost button under the search
bar, "Search by meaning", names the model and the hosts it downloads from. Until
it is pressed, search matches words and nothing is requested. Query embedding + cosine over the in-memory index is synchronous and
must feel instant (<50ms typical); a 250ms debounce absorbs typing.

Status bar (bottom, fixed): `domain · N nodes · index: <model_id> · webllm:
ready|unavailable|off`. Mono, `--text-tertiary`, 11px.

### 4 · Node detail panel

Slides in from the right when a result card (or link chip, or source chip)
is clicked. Contents top-to-bottom:

- breadcrumb path (mono, tertiary): `corpus / <class> / <name>`
- the corpus revision (mono, tertiary), and whether files had changed since it.
  A missing address shows it too: a citation is followed long after it is made
- node label as display-font heading; `?`-prefixed labels keep the `?`
  (open questions are first-class, not decorated away)
- class badge + `[verified]`/`[inference]`/`[open]` markers found in the body
- the description as prose in serif, 16px/1.7, each claim marker drawn where it
  is written, so it reads against its own sentence
- a relative link in prose opens the entry it names. One to a file the page does
  not hold shows its words alone, and never its path
- properties as a definition list; unknown fields shown, not hidden. A file the
  CLI cannot parse says so
- the file as written, in a closed disclosure group
- **links**: a row per edge — the relationship in mono, then the other end as a
  link — under "links to" and "linked from". A citation opens its catalog
  source, which has the same panel: description, frontmatter, body, "cited by".
  (This replaced a one-hop SVG star, which named no relationship and clipped
  its labels.)
- **claims**: a closed disclosure group, a row per claim the CLI counts, its
  standing before its words
- "Ask about this node" ghost button — seeds the chat input with the node
  label and switches the panel to chat (only when WebLLM is available).

### 5 · Chat (WebGPU available)

Same right panel, tab-switched with node detail ("detail | chat", underline
tabs). Before first use, an explicit consent card: model name, download size
("Llama-3.2-1B · ~880 MB download, cached by your browser"), a gold "Download
and enable" action and a ghost "Not now". No download starts without consent.

Thread: user turns right-aligned ui font; assistant turns serif, streamed.
The model is given the index's five best rows. With no index loaded it is given
what the corpus holds, then the nodes themselves: those sharing words with the
question first, then the rest, up to 8,000 bytes. A small corpus fits whole.
Below each assistant turn, a **sources row**: node chips (label + class
badge) for every node passed as context — click opens detail. Grounding is
visible, always.

### 6 · Chat (WebGPU unavailable)

Same panel position — named, not hidden: a quiet card reading "On-device
generation requires WebGPU. Retrieval is fully available — use the results
to explore the corpus." `--surface-overlay`, no error color: absence of a
capability is not a failure state. No disabled inputs, no greyed ghosts.

### 7 · Graph view

A "graph" tab beside "search" in state 3, which widens the column. It draws
the whole corpus as hand-written SVG, with no library. The layout is
deterministic: class clusters on a circle, then a bounded force pass. Edges are
one gold path at 45% opacity, undirected. A node's shape and fill carry its
standing (circle verified, diamond inference, square open, hollow triangle
untagged), so standing never rests on colour alone. Two checkbox fieldsets
filter by class and by standing; a filtered-out node hides its links. A node
left without links goes in a dashed "isolated" band below the rest. Each node
is focusable, named, and opens the detail panel on click, Enter or Space.
Above 150 visible nodes, labels show only in each node's title.

### Addresses

`#<class>/<name>` is a node and `#catalog/<name>.md` a source. The fragment opens
the panel, so back, bookmarks and links from elsewhere work. An address the
corpus does not hold opens a panel that says so. "close" clears it.

`node/<class>/<name>` is a node's public address on a host. The file there
(`node.html`) shows nothing: it sends the browser to the page's fragment.

## Component inventory

| Component | Used in | Notes / DS mapping |
|---|---|---|
| Search bar | 3 | forms input tokens; debounced |
| Result card | 3 | `NodeCard` lineage: label, one-line description, class badge, similarity score (mono, right), link counts |
| Class badge | 3, 4, 5 | `Badge` component, default variant |
| Claim marker | 4 | `ClaimMarker` — `[verified]` / `[inference]` / `[open]` |
| Detail panel | 4, 5, 6 | 400px right dock; tabs when chat exists |
| Link row | 4 | relationship (mono, accent) over the other end's label |
| Chat turn | 5 | user (ui font) / assistant (serif, streamed) |
| Source chip | 5 | node label + class; opens detail |
| Consent card | 5 | model size disclosure before download |
| Status bar | 3–6 | mono, fixed bottom |
| Banner | 6, errors | `--surface-overlay`, never alarm-red for capability absence |

## Loading / progress UX detail

| Stage | Signal shown | Failure behavior |
|---|---|---|
| fetch bundle | "reading the vector index…" beside the button that asked | "Not available" and why → keyword search (expected under `file://`) |
| gunzip + untar | per-entry yield, entry count | the same |
| arrow parse | row count · dims | the same; with no index in the export the button is not offered |
| embedder init | the visitor's press first; then download MB progress beside the button | "Not available" and why → keyword search, stated plainly |
| webllm init | consent first; then staged progress from the engine | banner per state 6 |

Degraded retrieval (no index or no embedder) is labeled in both the status
bar and each response payload (`"degraded": true`) — honesty at the edges.

## Token mapping

| Role | Token |
|---|---|
| Page background | `--surface-base` |
| Cards, panels, search bar | `--surface-raised` + `--border-ui` + `--shadow-xs` |
| Primary action (consent, load) | `--action-bg` / `--action-fg` |
| Ghost actions | `--action-ghost-*` |
| Node label headings | `--font-display`, weight 400 |
| Node body text | `--font-serif`, 16px / 1.8 |
| Paths, scores, hashes, status bar | `--font-mono`, `--text-tertiary` |
| UI chrome | `--font-ui`, 12–13px |
| Similarity score, edges | `--gold-500` family |
| Claim markers | `--status-{verified,inference,open}-*` |
| Focus | `--border-focus` |
| Panel motion | `--motion-slow` |

Sentence case everywhere. No emoji; `→ · —` where semantically earned. Copy
register per the design system: precise, unhurried, no marketing.
