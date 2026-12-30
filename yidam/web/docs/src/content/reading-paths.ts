// The first match supplies the related pages when a chapter, walkthrough or
// reference belongs to more than one path.
type Path = [chapter: string, example: string, reference: string, section?: string];
const paths: Path[] = [
  ['visual-guide', 'property-research', 'information-architecture'],
  ['inside-a-query', 'incident-retrospectives', 'cli-reference#the-query-language', 'Query language'],
  ['inside-retrieval', 'language-documentation', 'cli-reference#index-and-embeddings', 'Index and embeddings'],
  ['inside-a-proposal', 'assurance-case', 'cli-reference#propose-is-deliberately-small', 'Proposal rules'],
  ['agent-walkthrough', 'agent-facing-knowledge-base', 'mcp-server#3-choose-the-right-tool', 'MCP tool selection'],
  ['two-agents', 'rulebook-under-amendment', 'git-branch-model'],
  ['when-agents-disagree', 'genealogy', 'constitutional-governance'],
  ['anatomy-of-a-tag', 'genealogy', 'vocabulary#claim-confidence-markers', 'Claim confidence markers'],
  ['new-evidence', 'design-bible', 'configuration#due', 'Review clocks'],
  ['across-repositories', 'controls-over-an-inventory', 'sharing-derivations'],
  ['trace-a-claim', 'obligations-register', 'cli-reference#derive', 'Derivation checks'],
  ['inside-a-query', 'museum-provenance', 'information-architecture#catalog-node-structure', 'Catalog nodes'],
  ['trace-a-claim', 'investigative-journalism', 'cli-reference#what-rests-on-a-node', 'What rests on a node'],
  ['inside-a-query', 'curriculum-map', 'cli-reference#coverage-what-the-corpus-lacks', 'Coverage checks'],
  ['across-repositories', 'two-ceilings-over-one-inventory', 'sharing-derivations#path-dependencies', 'Path dependencies'],
  ['across-repositories', 'one-role-over-many-corpora', 'sharing-derivations#what-changes-once-a-dependency-is-installed', 'Installed dependencies'],
  ['new-evidence', 'a-change-to-an-inventory', 'cli-reference#the-corpus-and-its-history', 'Corpus history'],
  ['visual-guide', 'corpus-to-warehouse', 'domain-computer#calculators', 'Calculators'],
];

export function readingPath(id: string) {
  const path = paths.find(([chapter, example, reference]) =>
    id === chapter || id === 'walkthroughs/' + example || id === reference.split('#')[0]);
  if (!path) return;
  const [chapter, example, reference, section] = path;
  return [
    { kind: 'How yidam works', target: chapter },
    { kind: 'Walkthrough', target: 'walkthroughs/' + example },
    { kind: 'Reference', target: reference, section },
  ];
}
