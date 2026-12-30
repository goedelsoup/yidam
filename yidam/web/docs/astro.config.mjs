import { defineConfig } from 'astro/config';
import react from '@astrojs/react';
import starlight from '@astrojs/starlight';
import { DOCS_BASE, publishedIds, resolveFrom } from './src/content/docs-source.ts';
import { llmsTxt } from './src/llms-txt.mjs';

// The site is served from `/docs` on the project's own domain, so `base` is part of
// every URL Starlight generates and part of every link the loader rewrites. `site`
// is what makes the sitemap and the canonical URLs absolute; without it Astro
// skips the sitemap entirely, which it did for as long as this site had no host.
const SITE = 'https://yidam.rigp.ai';
const BASE = '/docs';
const TITLE = 'yidam';
const DESCRIPTION = 'Knowledge graphs in git that people and agents write together, with a CLI that checks every change';

const sidebar = [
  // The site's root is a page of its own (#2273): one transcript of the gate, then three routes
  // into this group. It is `docs/index.md`, listed by `link` rather than `slug` because a slug
  // of `index` would be published at `/index/`, and `sidebarSlugs` counts the link as the page.
  {
    label: 'YIDAM',
    items: [
      { label: 'Overview', link: '/' },
      { slug: 'quickstart', label: 'Quickstart' },
      { slug: 'installation', label: 'Installation' },
      { slug: 'first-corpus-by-hand', label: 'Build a graph by hand' },
      { slug: 'connect-an-agent', label: 'Connect an agent' },
      { slug: 'what-yidam-is', label: 'What yidam is' },
    ],
  },
  // Keep the two learning paths together. Starlight expands the current subgroup.
  {
    label: 'Guides',
    items: [
      { slug: 'guides', label: 'Choose a guide' },
      {
        label: 'How yidam works',
        collapsed: true,
        items: [
          { slug: 'visual-guide', label: 'How yidam works' },
          { slug: 'inside-a-query', label: 'Inside a query' },
          { slug: 'inside-retrieval', label: 'How search ranks results' },
          { slug: 'inside-a-proposal', label: 'Review an agent draft' },
          { slug: 'agent-walkthrough', label: 'From question to answer' },
          { slug: 'two-agents', label: 'Two agents, one graph' },
          { slug: 'when-agents-disagree', label: 'When agents disagree' },
          { slug: 'anatomy-of-a-tag', label: 'Anatomy of a tag' },
          { slug: 'new-evidence', label: 'When evidence changes' },
          { slug: 'across-repositories', label: 'Across repositories' },
          { slug: 'trace-a-claim', label: 'Trace a claim' },
        ],
      },
      {
        label: 'Walkthroughs',
        collapsed: true,
        items: [
          { slug: 'walkthroughs/property-research', label: 'Property research' },
          { slug: 'walkthroughs/investigative-journalism', label: 'Investigative journalism' },
          { slug: 'walkthroughs/incident-retrospectives', label: 'Incident retrospectives' },
          { slug: 'walkthroughs/corpus-to-warehouse', label: 'Corpus to warehouse' },
          { slug: 'walkthroughs/controls-over-an-inventory', label: 'Check an inventory against a policy' },
          { slug: 'walkthroughs/a-change-to-an-inventory', label: 'Compare inventory revisions' },
          { slug: 'walkthroughs/two-ceilings-over-one-inventory', label: 'Apply two policies to one inventory' },
          { slug: 'walkthroughs/one-role-over-many-corpora', label: 'Compare repositories (recorded)' },
          { slug: 'walkthroughs/genealogy', label: 'Genealogy' },
          { slug: 'walkthroughs/museum-provenance', label: 'Museum provenance (sketch)' },
          { slug: 'walkthroughs/language-documentation', label: 'Language documentation' },
          { slug: 'walkthroughs/obligations-register', label: 'Obligations register' },
          { slug: 'walkthroughs/rulebook-under-amendment', label: 'Rulebook under amendment' },
          { slug: 'walkthroughs/curriculum-map', label: 'Curriculum map (sketch)' },
          { slug: 'walkthroughs/assurance-case', label: 'Assurance case (sketch)' },
          { slug: 'walkthroughs/design-bible', label: 'Design bible (sketch)' },
          { slug: 'walkthroughs/agent-facing-knowledge-base', label: 'Agent-facing knowledge base (sketch)' },
        ],
      },
    ],
  },
  {
    label: 'Reference',
    items: [
      { slug: 'reference', label: 'Find a reference' },
      {
        label: 'CLI and tools',
        collapsed: true,
        items: [
          { slug: 'cli-reference', label: 'CLI reference' },
          { slug: 'configuration', label: 'Configuration' },
          { slug: 'editor-setup', label: 'Editor setup' },
          { slug: 'mcp-server', label: 'MCP server and tools' },
          { slug: 'artifact-vaults', label: 'Artifact vaults' },
          { slug: 'source-packs', label: 'Source packs' },
          { slug: 'sharing-derivations', label: 'Sharing a derivation' },
          { slug: 'cluster-runs', label: 'Running on a cluster' },
          { slug: 'threat-model', label: 'Threat model' },
          { slug: 'troubleshooting', label: 'Troubleshooting' },
          // Beside troubleshooting rather than under 'The project' with `versioning`.
          // `versioning` explains why four layers move independently, which is read
          // once; this is read when a working setup starts behaving differently, which
          // is the same moment somebody opens Troubleshooting.
          { slug: 'upgrading', label: 'Upgrade notes' },
        ],
      },
      {
        // One line, written by `scripts/trim-upgrade-notes.py` when a release is filed. A line
        // per page would move every line below it, which RFC-0030 cites by number.
        label: 'Older upgrade notes',
        collapsed: true,
        items: [{ slug: 'upgrading-0-35-to-0-39', label: '0.35 to 0.39' }, { slug: 'upgrading-0-30-to-0-34', label: '0.30 to 0.34' }, { slug: 'upgrading-0-25-to-0-29', label: '0.25 to 0.29' }, { slug: 'upgrading-0-20-to-0-24', label: '0.20 to 0.24' }, { slug: 'upgrading-0-15-to-0-19', label: '0.15 to 0.19' }, { slug: 'upgrading-0-10-to-0-14', label: '0.10 to 0.14' }, { slug: 'upgrading-0-5-to-0-9', label: '0.5 to 0.9' }], // trim-upgrade-notes
      },
      {
        label: 'Ontology',
        collapsed: true,
        items: [
          { slug: 'ontology/what-an-ontology-is', label: 'What an ontology is' },
          { slug: 'ontology/choosing-an-alignment', label: 'Choosing an alignment' },
          { slug: 'ontology/alignment-in-practice', label: 'Alignment in practice' },
        ],
      },
      {
        label: 'Governance',
        collapsed: true,
        items: [
          { slug: 'sangha-resolution-flow', label: 'Sangha resolution' },
          { slug: 'constitutional-governance', label: 'Constitutional governance' },
          { slug: 'conduct-norms', label: 'Conduct norms' },
        ],
      },
      {
        label: 'The model',
        collapsed: true,
        items: [
          { slug: 'vocabulary', label: 'Vocabulary' },
          { slug: 'information-architecture', label: 'Information architecture' },
          { slug: 'git-branch-model', label: 'Git branch model' },
          { slug: 'bootstrap-flow', label: 'Bootstrap flow' },
          { slug: 'domain-computer', label: 'Domain computer' },
          { slug: 'web-interface', label: 'Web interface' },
        ],
      },
    ],
  },
  {
    label: 'The project',
    items: [
      { slug: 'contributing', label: 'Contributing' },
      // Beside `contributing` rather than under 'The model': this is a rule set for somebody
      // about to write a page, which is the same moment they open Contributing. It states the
      // tier every page belongs to, so it is also what `aesthetic-direction` is measured
      // against — the register that page commits to is Tier 3's whole justification.
      { slug: 'style-guide', label: 'Documentation style guide' },
      { slug: 'versioning', label: 'Versioning and releases' },
      { slug: 'aesthetic-direction', label: 'Aesthetic direction' },
    ],
  },
  {
    label: 'Quality',
    items: [
      { slug: 'quality-rubric', label: 'Quality rubric' },
      { slug: 'test-harness', label: 'Test harness' },
      { slug: 'post-genesis-measurement', label: 'Post-genesis measurement' },
      // A `link` rather than a `slug`: `/quality/` is not a Starlight route and has no entry
      // in the content collection. It is a segment of this deployment with its own layout,
      // built from `src/pages/quality/`, and `sidebarSlugs` below collects slugs only — so
      // the bidirectional gate neither demands a page for it nor calls it unlisted.
      //
      // Root-relative and WITHOUT `base`, which Starlight prepends itself. Writing
      // `${BASE}/quality/` here — for the reason `docs_site.rs` exists, that a literal
      // `/yidam/quality/` beside a `base` that moved is a working site and a dead link —
      // doubled it instead: the deployed site linked to `/yidam/yidam/quality/`, which 404s,
      // from every page, from #467 until #466 found it. The reasoning was right and the fix
      // was the opposite of the one it called for. `check-anchors.mjs` is what noticed.
      { link: '/quality/', label: 'Measurements' },
    ],
  },
  {
    // Keep the existing RFC index URL as the section landing page.
    label: 'RFCs',
    collapsed: true,
    items: [
      { slug: 'rfcs/README', label: 'Browse RFCs' },
      { slug: 'rfcs/0001-report-contract', label: '0001 · The report contract' },
      { slug: 'rfcs/0002-node-model-unification', label: '0002 · Node-model unification' },
      { slug: 'rfcs/0003-feature-gated-reports-binary', label: '0003 · Feature-gated builds' },
      { slug: 'rfcs/0004-drift-detection', label: '0004 · Drift detection' },
      { slug: 'rfcs/0005-mcp-tool-contract', label: '0005 · One MCP tool contract' },
      { slug: 'rfcs/0006-correctness-reconciliation', label: '0006 · Correctness reconciliation' },
      { slug: 'rfcs/0007-python-index-layer', label: '0007 · The Python index layer' },
      { slug: 'rfcs/0008-emergent-claims', label: '0008 · Emergent claims' },
      { slug: 'rfcs/0009-resolution-executor', label: '0009 · Resolution execution' },
      { slug: 'rfcs/0010-evolution-lineage', label: '0010 · Evolution lineage' },
      { slug: 'rfcs/0011-partial-sangha', label: '0011 · Partial-sangha resolutions' },
      { slug: 'rfcs/0012-elector-attestation', label: '0012 · Elector attestation' },
      { slug: 'rfcs/0013-node-model-close', label: '0013 · Closing the node model' },
      { slug: 'rfcs/0014-node-rename', label: '0014 · Node rename' },
      { slug: 'rfcs/0015-epistemic-log', label: '0015 · An epistemic log' },
      { slug: 'rfcs/0016-editor-surface', label: '0016 · The editor surface' },
      { slug: 'rfcs/0017-assertion-surface', label: '0017 · The assertion surface' },
      { slug: 'rfcs/0018-query-surface', label: '0018 · The query surface' },
      { slug: 'rfcs/0019-external-citation', label: '0019 · External citation' },
      { slug: 'rfcs/0020-proposal-surface', label: '0020 · The proposal surface' },
      { slug: 'rfcs/0021-diff-alignment', label: '0021 · Diff-to-ontology alignment' },
      { slug: 'rfcs/0022-semantic-alignment', label: '0022 · Semantic alignment' },
      { slug: 'rfcs/0023-remote-vaults', label: '0023 · Remote vaults' },
      { slug: 'rfcs/0024-policy-as-code', label: '0024 · Policy as code' },
      { slug: 'rfcs/0025-quality-surface', label: '0025 · The instrument, turned around' },
      { slug: 'rfcs/0026-orchestrator-layer', label: '0026 · The orchestrator layer' },
      { slug: 'rfcs/0027-openai-profile', label: '0027 · The openai profile' },
      { slug: 'rfcs/0028-kuten-layer', label: '0028 · The kuten layer' },
      { slug: 'rfcs/0029-write-tier', label: '0029 · The write tier' },
      { slug: 'rfcs/0030-standalone-editor', label: '0030 · The standalone editor' },
      { slug: 'rfcs/0031-node-prose-model', label: '0031 · The node prose model' },
      { slug: 'rfcs/0032-reference-grammar', label: '0032 · The reference grammar' },
      { slug: 'rfcs/0033-remote-vector-index', label: '0033 · A remote vector index' },
      { slug: 'rfcs/0034-local-citation', label: '0034 · A claim resting on a node beside it' },
      { slug: 'rfcs/0035-class-extent', label: '0035 · What a class is meant to span' },
      { slug: 'rfcs/0036-yidam-level-change', label: '0036 · An yidam-level change' },
      { slug: 'rfcs/0037-open-question-marker', label: '0037 · An open question is a node' },
      { slug: 'rfcs/0038-rules-and-evidence', label: '0038 · A rule is separable from its essay' },
      { slug: 'rfcs/0039-occasion-scoped-read', label: '0039 · A read is scoped to the occasion' },
      { slug: 'rfcs/0040-numeric-property-type', label: '0040 · A numeric property type' },
      { slug: 'rfcs/0041-typed-property-columns', label: '0041 · Typed property columns' },
      { slug: 'rfcs/0042-typed-calculator-arm', label: '0042 · A calculator whose purity is a closed scope and a typecheck' },
      { slug: 'rfcs/0043-inline-regen-and-count', label: '0043 · An inline REGEN block and the count generator' },
      { slug: 'rfcs/0044-declared-value-set', label: '0044 · A declared value set' },
      { slug: 'rfcs/0045-derivation-check', label: '0045 · A refusal is declared, and a derivation is checked' },
      { slug: 'rfcs/0046-quotation-property-type', label: '0046 · A quotation property type' },
      { slug: 'rfcs/0047-sealed-domain-articles', label: '0047 · A domain article is sealed by the genesis commit' },
      { slug: 'rfcs/0048-source-packs', label: '0048 · A source is named by what it is (source packs)' },
      { slug: 'rfcs/0049-warehouse-contract', label: '0049 · Warehouse contract' },
      { slug: 'rfcs/0050-list-property-type', label: '0050 · A list property type' },
      { slug: 'rfcs/0051-code-artifact-pin', label: '0051 · The code-artifact pin' },
      { slug: 'rfcs/0052-receipt-revalidation', label: '0052 · Receipt re-validation' },
      { slug: 'rfcs/0053-derived-used-by', label: '0053 · Derived used-by' },
      { slug: 'rfcs/0054-fold-derived-commits', label: '0054 · Folding derived commits' },
      { slug: 'rfcs/0055-watch-ledger-off-main', label: '0055 · The watch ledger off main' },
      { slug: 'rfcs/0056-calculator-kit', label: '0056 · The calculator kit' },
      { slug: 'rfcs/0057-claim-provenance', label: '0057 · Declared refusals' },
      { slug: 'rfcs/0058-signal-citations', label: '0058 · Signal citations' },
      { slug: 'rfcs/0059-dataset-tables', label: '0059 · Dataset tables' },
      { slug: 'rfcs/0060-embed-passages', label: '0060 · Embed passages' },
      { slug: 'rfcs/0061-unanswerable-open-claims', label: '0061 · Unanswerable open claims' },
      { slug: 'rfcs/0062-kuten-reads-the-corpus-register', label: '0062 · The corpus register in kuten' },
      { slug: 'rfcs/0063-tonpa-pins-an-export', label: '0063 · tonpa pins an export' },
      { slug: 'rfcs/0064-a-projected-corpus', label: '0064 · a projected corpus' },
      { slug: 'rfcs/0065-template-age', label: '0065 · template age' },
      { slug: 'rfcs/0066-upgrade-offers', label: '0066 · upgrade offers' },
      { slug: 'rfcs/0067-one-landing-per-plan', label: '0067 · one landing per plan' },
      { slug: 'rfcs/0068-a-spec-asset', label: '0068 · a spec asset' },
      { slug: 'rfcs/0069-a-worktree-reads-the-main-index', label: '0069 · a worktree reads the main index' },
      { slug: 'rfcs/0070-a-gate-reads-the-staged-tree', label: '0070 · a gate reads the staged tree' },
      { slug: 'rfcs/0071-a-class-declares-its-metrics', label: '0071 · a class declares its metrics' },
      { slug: 'rfcs/0072-an-edge-declares-how-many', label: '0072 · an edge declares how many' },
      { slug: 'rfcs/0073-a-profile-drafts-a-table-declaration', label: '0073 · a profile drafts a table declaration' },
      { slug: 'rfcs/0074-duckdb-is-the-second-warehouse-dialect', label: '0074 · duckdb is the second warehouse dialect' },
      { slug: 'rfcs/0075-a-skill-declares-where-it-stops', label: '0075 · a skill declares where it stops' },
      { slug: 'rfcs/0076-a-node-or-class-declares-other-names', label: '0076 · a node or class declares other names' },
      { slug: 'rfcs/0077-covers-names-the-words-a-corpus-lacks', label: '0077 · covers names the words a corpus lacks' },
      { slug: 'rfcs/0078-a-declaration-reads-its-review-from-history', label: '0078 · a declaration reads its review from history' },
      { slug: 'rfcs/0079-rules-read-another-corpus-through-a-role', label: '0079 · rules read another corpus through a role' },
      { slug: 'rfcs/0080-a-class-reads-its-fit-from-its-instances', label: '0080 · a class reads its fit from its instances' },
      { slug: 'rfcs/0081-outbound-tls-prefers-a-hybrid-key-exchange', label: '0081 · outbound TLS prefers a hybrid key exchange' },
      { slug: 'rfcs/0082-a-child-is-handed-an-allowlisted-environment', label: '0082 · a child is handed an allowlisted environment' },
      { slug: 'rfcs/0084-a-step-counts-its-links', label: '0084 · a step counts its links' },
      { slug: 'rfcs/0085-a-change-is-read-at-two-revisions', label: '0085 · a change is read at two revisions' },
      { slug: 'rfcs/0086-a-role-is-read-against-many-subjects', label: '0086 · a role is read against many subjects' },
      { slug: 'rfcs/0087-a-formula-reads-its-parameters-from-its-norm', label: '0087 · a formula reads its parameters from its norm' },
      { slug: 'rfcs/0088-a-reader-records-a-doubt', label: '0088 · a reader records a doubt' },
      { slug: 'rfcs/0089-an-edge-declares-it-never-loops', label: '0089 · an edge declares it never loops' },
      { slug: 'rfcs/0090-a-date-a-node-carries-comes-due', label: '0090 · a date a node carries comes due' },
      { slug: 'rfcs/0091-a-verified-claim-rests-on-a-decision-record', label: '0091 · a verified claim rests on a decision record' },
      { slug: 'rfcs/0092-a-session-names-the-corpus-it-holds', label: '0092 · a session names the corpus it holds' },
      { slug: 'rfcs/0093-a-restructuring-is-one-command', label: '0093 · a restructuring is one command' },
      { slug: 'rfcs/0094-the-ontology-comes-due', label: '0094 · the ontology comes due' },
      { slug: 'rfcs/0095-what-was-asked-for-and-is-not-modeled', label: '0095 · what was asked for and is not modeled' },
      { slug: 'rfcs/0096-the-ontology-is-revised-in-a-dialogue', label: '0096 · the ontology is revised in a dialogue' },
      { slug: 'rfcs/0097-an-edge-declares-a-link-qualifier', label: '0097 · an edge declares a link qualifier' },
      { slug: 'rfcs/0098-a-question-is-answered-from-evidence', label: '0098 · a question is answered from evidence' },
      { slug: 'rfcs/0099-what-1-0-promises', label: '0099 · what 1.0 promises' },
      { slug: 'rfcs/0100-a-corpus-is-split-along-a-measured-cut', label: '0100 · a corpus is split along a measured cut' },
      { slug: 'rfcs/0101-a-corpus-declares-what-it-must-answer', label: '0101 · a corpus declares what it must answer' },
      { slug: 'rfcs/0102-an-elector-authorizes-a-run-in-advance', label: '0102 · an elector authorizes a run in advance' },
      { slug: 'rfcs/0103-a-person-reads-claims-against-their-sources', label: '0103 · a person reads claims against their sources' },
      { slug: 'rfcs/0104-a-running-server-announces-itself', label: '0104 · a running server announces itself' },
      { slug: 'rfcs/0105-an-organization-bounds-a-corpus-configuration', label: '0105 · an organization bounds what a corpus configures' },
    ],
  },
  {
    label: 'Research',
    collapsed: true,
    items: [
      { slug: 'research/README', label: 'Explore research' },
      { slug: 'research/link-drift', label: 'Link drift in a corpus' },
      { slug: 'research/standing-drift', label: 'Standing drift in a corpus' },
      {
        label: 'Ontology-anchored path resolution',
        items: [
          { slug: 'research/system/README', label: 'Paper overview' },
          { slug: 'research/system/outline', label: 'Outline' },
          {
            label: 'Notes',
            collapsed: true,
            items: [
              { slug: 'research/system/notes/yidam-case', label: 'yidam case study' },
              { slug: 'research/system/notes/traversal-cost', label: 'Traversal cost' },
              { slug: 'research/system/notes/ontology-maps', label: 'Ontology maps' },
              { slug: 'research/system/notes/focused-scan', label: 'Focused scan' },
              { slug: 'research/system/notes/efficiency', label: 'Efficiency analysis' },
            ],
          },
        ],
      },
      {
        label: 'Catching up a new corpus',
        items: [
          { slug: 'research/rfc-0101-review', label: 'Review of RFC-0101' },
          { slug: 'research/objectives/README', label: 'Objectives field study' },
          { slug: 'research/unattended-rounds/README', label: 'Pilot: unattended rounds' },
          { slug: 'research/unattended-rounds/PROMPT', label: 'The prompt' },
          { slug: 'research/unattended-rounds/AUDIT', label: 'The audit' },
          { slug: 'research/unattended-rounds/corpus-c', label: 'Corpus C worksheet' },
        ],
      },
    ],
  },
];

// ── the sidebar is the only way in ───────────────────────────────────────────
// Starlight builds a page for every entry the loader returns, whether or not the
// sidebar names it. This site shipped seventeen RFCs that way: rendered, routed,
// and reachable by nobody who did not already know the URL — the same failure as
// the site itself having no host. An unlisted page is not published, so a page
// with no sidebar entry fails the build rather than becoming quietly invisible.
//
// It runs in both directions: an entry naming a page that no longer exists is a
// dead sidebar link, and Starlight's own error for that arrives later and says
// less.
function sidebarSlugs(items, found = new Set()) {
  for (const item of items) {
    if (item.slug) found.add(item.slug);
    // The root page is reached by a link, and Starlight serves the page whose id is `index` there.
    if (item.link === '/') found.add('index');
    if (item.items) sidebarSlugs(item.items, found);
  }
  return found;
}

const listed = sidebarSlugs(sidebar);
const built = publishedIds(resolveFrom(import.meta.url, DOCS_BASE));

const unlisted = built.filter((id) => !listed.has(id));
const stale = [...listed].filter((slug) => !built.includes(slug));

if (unlisted.length > 0 || stale.length > 0) {
  throw new Error(
    [
      unlisted.length > 0 &&
        `docs/ has ${unlisted.length} page(s) missing from the sidebar in astro.config.mjs:\n` +
          unlisted.map((id) => `  ${id}`).join('\n') +
          `\nAdd a sidebar entry, or add the id to UNPUBLISHED in src/content/docs-source.ts.`,
      stale.length > 0 &&
        `the sidebar names ${stale.length} page(s) that docs/ does not have:\n` +
          [...stale].map((s) => `  ${s}`).join('\n'),
    ]
      .filter(Boolean)
      .join('\n\n'),
  );
}

export default defineConfig({
  site: SITE,
  base: BASE,
  integrations: [
    // The quality routes (#467) render the design system's own React components — the first
    // consumer `yidam/design/components/` has ever had. No `client:*` directive appears on
    // any of them, so this is a build-time renderer: React produces HTML and none of it is
    // shipped to a reader. The alternative was re-implementing a status meter and a coverage
    // bar in Astro, which is the second copy #465 spent a phase removing.
    react(),
    starlight({
      title: TITLE,
      description: DESCRIPTION,
      // Two sources rather than one: the mark is monochrome ink, and an <img> cannot
      // inherit the page's theme, so the dark header needs its own file. Starlight picks
      // between them; both are copied by `mise run design-update`.
      logo: {
        light: './src/assets/logo-mark.svg',
        dark: './src/assets/logo-mark-dark.svg',
        replacesTitle: true,
      },
      customCss: ['./src/styles/custom.css'],
      social: [
        {
          icon: 'github',
          label: 'GitHub',
          href: 'https://github.com/goedelsoup/yidam',
        },
      ],
      // The Markdown H1 supplies the page title. The title slot links related pages.
      components: {
        SiteTitle: './src/components/SiteTitle.astro',
        MarkdownContent: './src/components/MarkdownContent.astro',
        Search: './src/components/Search.astro',
        PageTitle: './src/components/PageTitle.astro',
      },
      routeMiddleware: './src/route-middleware.ts',
      sidebar,
    }),
    // `llms.txt` beside the pages (#2277), from this same sidebar: the reading order a person
    // gets from the navigation, shaped for an agent. `docs_site.rs` checks it lists every entry.
    llmsTxt({ title: TITLE, description: DESCRIPTION, sidebar }),
  ],
});
