# Integrating “How yidam works”

**Guides** groups the ten visual chapters and the domain walkthroughs.
**Reference** groups CLI and tools, ontology, governance and the model.
The header switches between the two sections. Each has its own sidebar.
In Guides, **How yidam works** and **Walkthroughs** are peers. In Reference,
the four subject groups sit directly beneath the landing link.
The four recorded exercises work with native controls and CSS.

## How docs and guides share the site

The [homepage](../../../docs/index.md) offers two starting points.
[Guides](../../../docs/guides.md) helps readers try a workflow.
[Reference](../../../docs/reference.md) helps readers look up a command, setting
or rule. Both are Markdown pages in the same Astro/Starlight build. Each
version that includes them has its own `guides/` and `reference/` routes.

The [header](src/components/SiteTitle.astro) uses the first entry in each
[sidebar section](astro.config.mjs) for its link. Keep the landing pages
first, before the collapsible groups. The active link identifies the current
section, including on narrow screens. The [homepage](../../../docs/index.md)
and both landing pages use their first list for the primary choices. Give each
item one descriptive link with a bold task and one short explanation.

Choose common tasks for these pages. Keep the complete inventory in the
sidebar. Link directly to a useful heading when a command has a long reference.
The [navigation test](test/reading-paths.mjs) checks these routes, the active
section and versioned destinations in the rendered site.

| Reader needs | Where to edit | Example URL in a build containing these changes |
| --- | --- | --- |
| Explain a command or contract | [CLI and tools](../../../docs/cli-reference.md) and related reference pages | `/yidam/main/cli-reference/` |
| Teach a workflow through a specific domain | [Walkthroughs](../../../docs/walkthroughs/) | `/yidam/main/walkthroughs/property-research/` |
| Explain the shared architecture step by step | [How yidam works](../../../docs/visual-guide.md) and its nine companion chapters | `/yidam/main/visual-guide/` |
| Explore an example dataset | [Example exports](scripts/corpora.mjs) | `/yidam/main/corpora/streamflow/` |

The [source mapping](src/content/docs-source.ts) derives URLs from paths under
`docs/`. Sidebar groups control navigation and reading order. Moving a page
between groups leaves its URL intact. Moving the Markdown file changes its URL.
[Route middleware](src/route-middleware.ts) scopes the sidebar and previous
and next links to the current section. The header, related links, search
labels and `llms.txt` still use the complete navigation. The standalone HTML reader is a review copy outside the Pages build.

Each version has its own sidebar, Pagefind index and `llms.txt`. The
[assembler](scripts/assemble.mjs) puts the latest release at `/yidam/`, the
development tree at `/yidam/main/` and retained versions under their version
prefixes. Switching versions preserves the page when available and otherwise
opens that version’s homepage. A new guide can therefore be available on
`main` before it appears at the root.

## Search across Guides and Reference

Open Search with Ctrl+K or Command+K. Search for `citation` and choose
**How yidam works** to find the two-repository lab. Choose **Reference** with
the same query to look up the contract. **Walkthrough** limits the results
to worked examples. **All docs** also includes project pages, RFCs and research.

Select a page title to start at the top or a heading to jump to that section.
From the search field, Down Arrow focuses the first matching section and Enter
opens it. Both fall back to the page title when the first result has no section
match. Tab reaches the filters, links and additional matches. Escape closes search.

[MarkdownContent](src/components/MarkdownContent.astro) writes the Pagefind
`kind` filter and result label from the active sidebar group. When adding a page,
put it in the right group and give each section a distinctive Markdown heading.
Keep repeated navigation and replay controls out of the index with
`data-pagefind-ignore`. Keep explanatory prose searchable.

Check [search](src/search.ts) in a built preview. Astro dev has no Pagefind
index. Open a nested walkthrough, search for `evidence`, switch among the three
types and follow a section link. Verify that the URL retains the release prefix
and the target is visible below the header. Check an unmatched term and switch
back to All docs without retyping.

## How to connect a topic

Above the heading, **Related pages** marks the current page and links to the other
two ways to read the topic. For example, **Inside a query** links to **Incident
retrospectives** and the CLI’s **Query language** section. From that section,
the links under the heading return to the diagram or the worked query.

1. Add or update a row in [reading paths](src/content/reading-paths.ts). Use
   the chapter slug, the walkthrough filename without its extension, and the
   reference slug. Include the heading fragment and a short label for a long page.
2. The [title component](src/components/PageTitle.astro) reads labels and
   versioned URLs from Starlight’s sidebar. The first row for a shared page
   supplies its default links. The current page has no self-link.
3. When targeting a section, add links there to the relevant chapter and
   walkthrough. Readers who arrive at a fragment skip the navigation above the H1.
4. The [navigation test](test/reading-paths.mjs) checks the rendered links
   against the groups in this version’s `llms.txt` and verifies the fragments.

## What the local build includes

The homepage also links to the rename exercise.
The [guide](../../../docs/visual-guide.md) starts with the same Low flow node and
ends with routes by question. Readers who start in the CLI, MCP, Git or governance
reference can enter at the relevant chapter and return through contextual links.

| Reader's question | Path through the guide | What the reader can check |
| --- | --- | --- |
| What is the graph? | Repository → query → retrieval | Predict which links break and which passages enter a context pack. |
| How does a change persist? | Proposal → end-to-end walkthrough | Compare the branch, checkout and search index after review. |
| What if writers disagree? | Two agents → disagreement | Distinguish a Git conflict from a dispute about evidence. |
| What if the evidence moves? | New evidence → repositories → claim trace | Find the pinned source and identify which downstream claim needs review. |

The [sidebar](astro.config.mjs) sets the chapter order for pagination and
[llms.txt](src/llms-txt.mjs). Keep existing slugs and heading IDs. Each chapter
has one entry, including the disagreement chapter linked from Governance.
The [loader](src/content/docs-loader.ts) reads the Markdown directly.
The [link rewriter](src/content/rewrite-repo-links.ts) resolves images and
enlargement links under the current version. No second content tree is needed.

## Review before merge

1. **Content review.** A maintainer familiar with the CLI walks from the rename to
   the next agent's query. A second reader starts at the memo and follows its
   citations backwards. Compare the documented results with the
   [evidence](../../../scripts/evidence-lab.py) and [citation](../../../scripts/citation-lab.py)
   labs using the matching CLI. Check that the prose distinguishes agent judgment
   from checks the binary enforces.
2. **Design review.** Use the [shared tokens](../../design/tokens.css) and
   [site typography](src/styles/custom.css). Diagrams retain a light paper
   background across themes. Check a dense retrieval figure and the confidence
   table in light and dark mode at 360 and 1280 CSS pixels and at 200% zoom.
   Check fallback fonts, legible arrows and labels, keyboard access to the SVG,
   and a text explanation for each figure. Test a raw Markdown preview as well.
3. **Build review.** From the repository root with the docs dependencies and
   matching yidam binary installed, run the following checks.

   ```sh
   mise run docs-lint
   mise run docs-check
   mise run docs-test
   mise run docs-build
   node yidam/web/docs/scripts/check-anchors.mjs yidam/web/docs/dist --base /yidam
   mise run docs-preview
   ```

   Check the two-way sidebar gate, prose budget, diagram token checks and all
   36 PNG/SVG pairs. Search for “Trace a claim” in Pagefind. Follow Next from
   the first chapter to the last and compare that order with the generated
   `llms.txt`. Check that “When agents disagree” follows “Two agents, one graph”.

## Release and recovery

Let the [existing Pages workflow](../../../.github/workflows/docs.yml) build each
version from its own ref. After merge, check `/yidam/main/visual-guide/` and open
a PNG and its SVG under `/yidam/main/diagrams/`. Verify a deep link from the
MCP reference and the final chapter in `/yidam/main/llms.txt`. Repeat at
`/yidam/` when the next release containing the guide becomes the default.
Older versions retain their original navigation.

If navigation is confusing, regroup the same slugs in the sidebar and rerun
the checks. If a figure fails, restore its last working SVG and PNG together.
For a failed deployment, keep the last successful Pages artifact live and
revert the affected changes together before rebuilding. Removing only sidebar
entries would fail the coverage gate.

## Maintaining the interactive exercises

| Chapter | Recorded interaction | Expected result |
| --- | --- | --- |
| [When evidence changes](../../../docs/new-evidence.md) | Six Git checkpoints | The gage changes before Low flow catches up. |
| [Across repositories](../../../docs/across-repositories.md) | Five MCP checks | Installing the correction blocks the old quote. Review restores a clean result. |
| [Trace a claim](../../../docs/trace-a-claim.md) | Six audience checks | Missing advice blocks the memo even when the surviving request is verified. |
| Trace a claim | Two readings | The recommendation changes while the installation log stays the same. |

The [loader](src/content/docs-loader.ts) replaces each invisible Markdown
marker with a [fieldset](src/content/replays.ts) at build time. The prose and
diagrams remain readable in other Markdown viewers. The page makes no live
Git or MCP calls. The recorded CLI version appears under each legend.
The citation and memo exercises share one run of the three-repository lab.

To refresh the [fixture](src/content/replays.json), put the matching CLI on
`PATH` and run these commands from the repository root.

```sh
python3 yidam/web/docs/scripts/record-replays.py
npm run --prefix yidam/web/docs test
```

The [recorder](scripts/record-replays.py) prints the temporary lab directories.
Compare the Git tags and saved JSON there with the fixture before committing.
Hashes can change between runs. Keep the fixture together so the same registry
editions appear in both chapters. The [replay tests](test/replays.mjs) check
the markers, controls, decisions and shared source revisions.

## Accessibility checks

**Diagrams.** The Markdown alt text states the takeaway. The SVG title names
the figure and its description gives the sequence, relationships or values.
The [link rewriter](src/content/rewrite-repo-links.ts) places that description
in a native **Text version** disclosure beside the enlargement link. Editing
the SVG updates both versions. In a Markdown viewer the inline image, alt text,
enlargement link and surrounding prose remain available.

**Replays.** A fieldset groups the radio buttons. Its legend names the exercise
and its description provides instructions. Each radio references its own
outcome through `aria-describedby`. All choices precede all results in the
document. Only the selected result is displayed and reachable with Tab in
browsers supporting `:has()`. The fallback shows the whole sequence.
The selected result is a named group containing a summary and definition list.
Keep summaries short and state a failure in words, even when the colour changes.

### Repeatable browser review

1. Open all ten pages at 320, 360, 390, 640, 768 and 1280 CSS pixels in each
   theme. Check page overflow, long code, table scrolling and pagination.
   Tab to a wide table and use the arrow keys to read later columns.
2. Open each **Text version** with Enter or a tap. Check that the text wraps.
   For the snapshot diagram, verify all four time points for all three readers.
   Open the standalone SVG and check its accessible name and description.
3. Tab into each replay, change choices with arrow keys and Tab to the visible
   result. Shift+Tab should return to the selected radio. In the accessibility
   tree, compare its description with the result summary. Confirm that the other
   panels are absent. Check the same choices with touch and JavaScript disabled.
4. Switch themes with the correction selected. Keep the selection and failed
   citation. Use the mobile menu to reach the next chapter.
5. In the offline copy, use **Skip to guide** and **Back to chapters**. Enlarge
   a figure, select **Full size**, pan with arrow keys and close with Escape.
   Focus should return to the same enlargement button.

The local Chromium review covered 36 diagrams and 19 replay states. An axe-core
4.10.3 scan of the article content with disclosures expanded reported no
violations in the selected WCAG A and AA rules at 360 and 1280 pixels in both
themes. These checks do not establish WCAG conformance.

### Manual assistive technology review before release

- With VoiceOver on iPhone or TalkBack on Android, swipe from the diagram
  through its enlargement link to the text version. Expand it and read the
  relationships without relying on position or colour.
- With VoiceOver or NVDA on desktop, check the fieldset name, selected state
  and short outcome. In the citation replay, select **Install correction**.
  Confirm the reader can reach the failed span and then **Review** without
  losing the current chapter. Check the table headers as you move across cells.
- Repeat at increased text size and in forced colours. Record the device,
  browser, reader and any missing or duplicated announcements.
