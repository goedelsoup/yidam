// Shiki has no bundled grammar for these languages. Cover the syntax used in
// the RFCs and walkthroughs, keeping the original fence names for readers.
const literals = [
  { name: 'string.quoted.double', match: '"(?:[^"\\\\]|\\\\.)*"' },
  { name: 'constant.numeric', match: '\\b\\d+(?:\\.\\d+)?\\b' },
  { name: 'constant.language', match: '\\b(?:true|false|null)\\b' },
];
const call = { name: 'entity.name.function', match: '\\b[A-Za-z_]\\w*(?=\\s*\\()' };

export const exampleLanguages = [
  {
    name: 'dafny',
    scopeName: 'source.dafny',
    repository: {},
    patterns: [
      { name: 'comment.line.double-slash', match: '//.*$' },
      { name: 'comment.block', begin: '/\\*', end: '\\*/' },
      ...literals,
      { name: 'keyword.control', match: '\\b(?:lemma|method|function|predicate|requires|ensures|assert|forall|exists|returns|decreases|invariant)\\b' },
      { name: 'storage.type', match: '\\b(?:string|int|nat|bool|real|char|seq|set|map)\\b' },
      { name: 'keyword.operator', match: '<==>|==>|:=|==|!=|&&|\\|\\||[<>!]' },
      call,
    ],
  },
  {
    name: 'rego',
    scopeName: 'source.rego',
    repository: {},
    patterns: [
      { name: 'comment.line.number-sign', match: '#.*$' },
      { name: 'string.quoted.other', begin: '`', end: '`' },
      ...literals,
      { name: 'keyword.control', match: '\\b(?:package|import|as|default|some|every|in|if|else|contains|not|with)\\b' },
      { name: 'variable.language', match: '\\b(?:input|data)\\b' },
      { name: 'keyword.operator', match: ':=|==|!=|<=|>=|[=<>|&]' },
      call,
    ],
  },
];
