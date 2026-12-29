# yidam documentation

[Read online](https://goedelsoup.github.io/yidam/) · [Quickstart](quickstart.md) · [Guides](guides.md) · [Reference](reference.md) · [Troubleshooting](troubleshooting.md)

[Explore a working graph in your browser](https://goedelsoup.github.io/yidam/main/corpora/streamflow/)
or [build your first corpus by hand](first-corpus-by-hand.md).

## Editing these docs

This directory is part of the yidam template and does **not** get copied into derived
repositories. It describes yidam, not any domain being bootstrapped. For the documentation
scaffold that derived repos receive, see [sadhana/docs/](../sadhana/docs/README.md).

Each push to `main` builds the [development docs](https://goedelsoup.github.io/yidam/main/).
The [site root](https://goedelsoup.github.io/yidam/) serves the latest release.
The [Pages workflow](../.github/workflows/docs.yml) uses the favicon and both header marks
from `main` for every version. A [logo change](../yidam/design/readme.md) reaches the stable
site on the next deployment. The pages and navigation still come from each release tag.

This README stays on GitHub.

## Contents

The sidebar in [`yidam/web/docs/astro.config.mjs`](../yidam/web/docs/astro.config.mjs) is the
contents table, and the [published site](https://goedelsoup.github.io/yidam/) is how to read it.
It is gated in both directions: a page missing from the sidebar fails the build, and a sidebar
entry naming no page fails too.

The build also writes that sidebar as an `llms.txt` for agents: one section per group, "Start
here" first. Each version carries its own beside its pages, so `main`'s is at
[`/yidam/main/llms.txt`](https://goedelsoup.github.io/yidam/main/llms.txt). The site root serves
the latest release's build, so `/yidam/llms.txt` arrives with the first release cut after #2277.

This file used to carry a second copy of that list. Nothing gated it, so it drifted — by the
time it was removed it had lost `artifact-vaults`, `upgrading`, five of six walkthroughs and
every research page. One contents table, and it is the gated one. The
[style guide](style-guide.md) records the rule.

## What belongs here

- Design documents for yidam features or architectural decisions
- ADRs (architecture decision records) for template-level choices
- Notes on the relationship between yidam layers (prelude, sadhana, samudaya, tools)
- Anything describing the template's own structure, not any derived repo's domain

What does **not** belong here: corpus nodes, domain knowledge, derived-repo documentation.
Those live in `corpus/`, the domain's `docs/`, or `sadhana/docs/` respectively.

New pages must be written to the [style guide](style-guide.md) and added to the sidebar, or the
docs build fails.

## Updating diagrams

See the [integration plan for **How yidam works**](../yidam/web/docs/visual-guide-integration.md)
for [how docs and guides share the site](../yidam/web/docs/visual-guide-integration.md#how-docs-and-guides-share-the-site),
accessibility review and release checks.

Edit the SVG in [the diagrams directory](../yidam/web/docs/public/diagrams/).
Use classes such as `fill-text-primary`, `stroke-border-ui` and `font-mono`.
Give the SVG a plain-text title and description with IDs `title` and `desc`.
The site uses the description for the expandable text version. Include arrow
directions, decision outcomes and table values that short alt text leaves out.
The renderer writes the embedded `<style>` block from the shared design tokens.
Keep confidence colours for explicitly labelled claim states. The PNG uses
the renderer's available fonts, so check long labels after regeneration.
Run `npm run --prefix yidam/web/docs diagrams` to regenerate the PNG previews with
the docs site's installed dependencies. Keep the SVG and its preview together.

Use a plain Markdown image for the PNG and a separate link to the SVG, as in
[Inside a proposal](inside-a-proposal.md). This keeps the preview visible in readers
that skip SVG or nested image links. The [diagram test](../yidam/web/docs/test/diagrams.mjs)
checks the Markdown, preview dimensions and published paths for each guide.
