import { readFileSync, readdirSync, existsSync } from 'node:fs'
import { join, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'
import { parse } from 'smol-toml'
import { describe, it, expect } from 'vitest'
import { readAliases } from '../src/alias.ts'
import { parseInstance, instanceToJson } from '../src/corpus.ts'
import { readStepContract, stepContractToJson } from '../src/step.ts'
import {
  composeEmbedText,
  splitPassages,
  type EmbedFields,
} from '../src/embed.ts'
import { classifyCommit, isRecognizedVerb } from '../src/git.ts'
import { findReachable, findCitations, type GraphEdge } from '../src/graph.ts'
import { maskFindings } from '../src/findings.ts'
import { scanMarkers, updateNodeRegen, updateRegen } from '../src/markers.ts'
import { parseClass, compileClassSchema, ClassParseError } from '../src/ontology.ts'
import {
  parseReference,
  renderReference,
  referenceConforms,
  kindFromWord,
  type Reference,
} from '../src/uri.ts'

const __filename = fileURLToPath(import.meta.url)
const __dirname = dirname(__filename)

const FIXTURES_DIR = join(__dirname, '../../parity/fixtures')

function loadFixtures(fn: string): Record<string, unknown>[] {
  const dir = join(FIXTURES_DIR, fn)
  if (!existsSync(dir)) return []
  return readdirSync(dir)
    .filter(f => f.endsWith('.toml'))
    .sort()
    .map(f => parse(readFileSync(join(dir, f), 'utf8')) as Record<string, unknown>)
}

// ── parse_instance ────────────────────────────────────────────────────────────
//
// Compared as parsed JSON, for `compile_class_schema`'s reason: key order is not part of the
// contract and three languages will not agree on it.
//
// Non-string scalar resolution is out of contract and the fixtures avoid it — `010` is the
// string "010" to serde_yaml, the number 10 here, and 8 to PyYAML. The one such divergence a
// corpus actually hits is the timestamp, and it IS in contract:
// `unquoted-dates-stay-text.toml` fails if this file stops passing `version: '1.2'` or the
// Python SDK puts its timestamp resolver back.

describe('parity: parse_instance', () => {
  const fixtures = loadFixtures('parse_instance')
  it('has fixtures', () => expect(fixtures.length).toBeGreaterThan(0))

  for (const fx of fixtures) {
    const inp = fx['input'] as Record<string, string>
    const exp = fx['expected'] as Record<string, string>
    it(fx['description'] as string, () => {
      const got = instanceToJson(parseInstance(inp['content']))
      expect(got).toEqual(JSON.parse(exp['instance']))
    })
  }
})

// ── classify_commit ───────────────────────────────────────────────────────────

describe('parity: classify_commit', () => {
  const fixtures = loadFixtures('classify_commit')
  it('has fixtures', () => expect(fixtures.length).toBeGreaterThan(0))

  for (const fx of fixtures) {
    const inp = fx['input'] as Record<string, string>
    const exp = fx['expected'] as Record<string, string>
    it(fx['description'] as string, () => {
      const event = classifyCommit(inp['hash'], inp['message'])
      expect(event.kind).toBe(exp['kind'])
      expect(event.verb).toBe(exp['verb'])
      expect(event.subject).toBe(exp['subject'])
    })
  }
})

// ── is_recognized_verb ────────────────────────────────────────────────────────

describe('parity: is_recognized_verb', () => {
  const fixtures = loadFixtures('is_recognized_verb')
  it('has fixtures', () => expect(fixtures.length).toBeGreaterThan(0))

  for (const fx of fixtures) {
    const inp = fx['input'] as Record<string, string>
    const exp = fx['expected'] as Record<string, boolean>
    it(fx['description'] as string, () => {
      expect(isRecognizedVerb(inp['verb'])).toBe(exp['recognized'])
    })
  }
})

// ── parse_markers ─────────────────────────────────────────────────────────────

describe('parity: parse_markers', () => {
  const fixtures = loadFixtures('parse_markers')
  it('has fixtures', () => expect(fixtures.length).toBeGreaterThan(0))

  for (const fx of fixtures) {
    const inp = fx['input'] as Record<string, string>
    const expected = fx['expected'] as Record<string, string>[]
    it(fx['description'] as string, () => {
      const scan = scanMarkers(inp['content'])
      const parsed = scan.markers
      expect(parsed).toHaveLength(expected.length)
      for (let i = 0; i < expected.length; i++) {
        expect(parsed[i].kind).toBe(expected[i]['kind'])
        if (parsed[i].kind === 'Template') {
          expect((parsed[i] as { kind: 'Template'; instruction: string }).instruction)
            .toBe(expected[i]['instruction'])
        } else {
          const m = parsed[i] as { kind: 'Regen'; command: string; content: string }
          expect(m.command).toBe(expected[i]['command'])
          expect(m.content).toBe(expected[i]['content'])
        }
      }

      // Absent means none, not "not checked". A fixture written before this field existed
      // is asserting that its input has no malformed block.
      const bad = (fx['expected_malformed'] as Record<string, unknown>[] | undefined) ?? []
      expect(scan.malformed).toHaveLength(bad.length)
      for (let i = 0; i < bad.length; i++) {
        expect(scan.malformed[i].command).toBe(bad[i]['command'])
        expect(scan.malformed[i].line).toBe(bad[i]['line'])
        expect(scan.malformed[i].fault).toBe(bad[i]['fault'])
        expect(scan.malformed[i].swallowedLines).toBe(bad[i]['swallowed_lines'])
        expect(scan.malformed[i].swallowedMarkers).toBe(bad[i]['swallowed_markers'])
      }
    })
  }
})

// ── update_regen ──────────────────────────────────────────────────────────────

describe('parity: update_regen', () => {
  const fixtures = loadFixtures('update_regen')
  it('has fixtures', () => expect(fixtures.length).toBeGreaterThan(0))

  for (const fx of fixtures) {
    const inp = fx['input'] as Record<string, string>
    const exp = fx['expected'] as Record<string, string>
    it(fx['description'] as string, () => {
      const result = updateRegen(inp['content'], inp['command'], inp['new_content'])
      expect(result).toBe(exp['content'])
    })
  }
})

// ── mask_findings ─────────────────────────────────────────────────────────────

describe('parity: mask_findings', () => {
  const fixtures = loadFixtures('mask_findings')
  it('has fixtures', () => expect(fixtures.length).toBeGreaterThan(0))

  for (const fx of fixtures) {
    const inp = fx['input'] as Record<string, string>
    const exp = fx['expected'] as Record<string, string>
    it(fx['description'] as string, () => {
      expect(maskFindings(inp['content'])).toBe(exp['content'])
    })
  }
})

// ── update_node_regen ─────────────────────────────────────────────────────────

describe('parity: update_node_regen', () => {
  const fixtures = loadFixtures('update_node_regen')
  it('has fixtures', () => expect(fixtures.length).toBeGreaterThan(0))

  for (const fx of fixtures) {
    const inp = fx['input'] as Record<string, string>
    const exp = fx['expected'] as Record<string, string>
    it(fx['description'] as string, () => {
      const result = updateNodeRegen(inp['content'], inp['command'], inp['new_content'])
      expect(result).toBe(exp['content'])
    })
  }
})

// ── compile_class_schema ──────────────────────────────────────────────────────

describe('parity: compile_class_schema', () => {
  const fixtures = loadFixtures('compile_class_schema')
  it('has fixtures', () => expect(fixtures.length).toBeGreaterThan(0))

  for (const fx of fixtures) {
    const inp = fx['input'] as Record<string, string>
    const exp = fx['expected'] as Record<string, unknown>
    it(fx['description'] as string, () => {
      // A fixture either refuses the document or compiles it; one that says neither is
      // ungraded, so it fails here rather than passing on whatever the parser did.
      if ('refused' in exp) {
        expect(exp['refused']).toBe(true)
        expect(() => parseClass(inp['name'], inp['content'])).toThrow(ClassParseError)
        return
      }
      const got = compileClassSchema(parseClass(inp['name'], inp['content']))
      // Compared as parsed JSON, not as text: key order and whitespace are not part of the
      // contract, and three languages will not agree on either.
      expect(got).toEqual(JSON.parse(exp['schema'] as string))
    })
  }
})

// ── find_reachable ────────────────────────────────────────────────────────────

function edgesOf(inp: Record<string, unknown>): GraphEdge[] {
  return (inp['edges'] as Record<string, string>[]).map(e => ({ from: e['from'], to: e['to'] }))
}

describe('parity: find_reachable', () => {
  const fixtures = loadFixtures('find_reachable')
  it('has fixtures', () => expect(fixtures.length).toBeGreaterThan(0))

  for (const fx of fixtures) {
    const inp = fx['input'] as Record<string, unknown>
    const exp = fx['expected'] as Record<string, string[]>
    it(fx['description'] as string, () => {
      expect(findReachable(edgesOf(inp), inp['node_path'] as string)).toEqual(exp['reachable'])
    })
  }
})

// ── find_citations ────────────────────────────────────────────────────────────

describe('parity: find_citations', () => {
  const fixtures = loadFixtures('find_citations')
  it('has fixtures', () => expect(fixtures.length).toBeGreaterThan(0))

  for (const fx of fixtures) {
    const inp = fx['input'] as Record<string, unknown>
    const exp = fx['expected'] as Record<string, string[]>
    it(fx['description'] as string, () => {
      expect(findCitations(edgesOf(inp), inp['node_path'] as string)).toEqual(exp['citations'])
    })
  }
})

// ── the reference grammar (RFC-0032) ──────────────────────────────────────────
//
// An optional string field is absent in TOML, which has no null. That is safe here because
// `parses`, `text` and `conforms` are all required — a fixture cannot be silently ungraded on
// the one thing its function answers, which is the hazard `expected_malformed` records from the
// other side.

function referenceOf(v: Record<string, unknown>): Reference {
  const kindWord = v['kind'] as string
  const kind = kindFromWord(kindWord)
  if (kind === null) throw new Error(`fixture names no kind: ${kindWord}`)
  return {
    corpus: (v['corpus'] as string | undefined) ?? null,
    kind,
    path: v['path'] as string,
    rev: (v['rev'] as string | undefined) ?? null,
    fragment: (v['fragment'] as string | undefined) ?? null,
  }
}

describe('parity: parse_reference', () => {
  const fixtures = loadFixtures('parse_reference')
  it('has fixtures', () => expect(fixtures.length).toBeGreaterThan(0))

  for (const fx of fixtures) {
    const inp = fx['input'] as Record<string, string>
    const exp = fx['expected'] as Record<string, unknown>
    it(fx['description'] as string, () => {
      const got = parseReference(inp['text'])
      if (exp['parses'] !== true) {
        expect(got).toBeNull()
        return
      }
      expect(got).not.toBeNull()
      expect(got).toEqual(referenceOf(exp))
    })
  }
})

describe('parity: render_reference', () => {
  const fixtures = loadFixtures('render_reference')
  it('has fixtures', () => expect(fixtures.length).toBeGreaterThan(0))

  for (const fx of fixtures) {
    const inp = fx['input'] as Record<string, unknown>
    const exp = fx['expected'] as Record<string, string>
    it(fx['description'] as string, () => {
      expect(renderReference(referenceOf(inp))).toBe(exp['text'])
    })
  }
})

describe('parity: reference_conforms', () => {
  const fixtures = loadFixtures('reference_conforms')
  it('has fixtures', () => expect(fixtures.length).toBeGreaterThan(0))

  for (const fx of fixtures) {
    const inp = fx['input'] as Record<string, unknown>
    const exp = fx['expected'] as Record<string, boolean>
    it(fx['description'] as string, () => {
      expect(referenceConforms(referenceOf(inp))).toBe(exp['conforms'])
    })
  }
})

// Every rendered reference parses back to what it was rendered from. Not a fixture directory of
// its own: the property is over the cases that already exist, and a third copy of them would be
// two lists to keep in step. It is what the shadowed-class rendering was chosen for.
describe('parity: a rendered reference parses back to itself', () => {
  const fixtures = loadFixtures('render_reference')
  it('has fixtures', () => expect(fixtures.length).toBeGreaterThan(0))

  for (const fx of fixtures) {
    const inp = fx['input'] as Record<string, unknown>
    it(fx['description'] as string, () => {
      const want = referenceOf(inp)
      const rendered = renderReference(want)
      expect(parseReference(rendered)).toEqual(want)
    })
  }
})

// ── compose_embed_text ────────────────────────────────────────────────────────
//
// All four field lists are required of every fixture, and that is deliberate. `EmbedFields`
// exists as a named shape rather than positional arrays so a caller cannot ask for one
// axis and silently miss another — the mistake this repository's own embedder made until #746
// and again until #717 — and a fixture format where an absent list meant "empty" would let the
// same omission back in one layer out.

describe('parity: compose_embed_text', () => {
  const fixtures = loadFixtures('compose_embed_text')
  it('has fixtures', () => expect(fixtures.length).toBeGreaterThan(0))

  for (const fx of fixtures) {
    const inp = fx['input'] as Record<string, unknown>
    const exp = fx['expected'] as Record<string, string>
    it(fx['description'] as string, () => {
      const list = (key: string): string[] => {
        const value = inp[key]
        if (!Array.isArray(value)) throw new Error(`[input] declares no \`${key}\``)
        return value as string[]
      }
      const fields: EmbedFields = {
        prose_keys: list('prose_keys'),
        prose_properties: list('prose_properties'),
        retrievable_properties: list('retrievable_properties'),
        alias_properties: list('alias_properties'),
      }
      expect(composeEmbedText(parseInstance(inp['content'] as string), fields)).toBe(exp['text'])
    })
  }
})

// ── split_passages ────────────────────────────────────────────────────────────

describe('parity: split_passages', () => {
  const fixtures = loadFixtures('split_passages')
  it('has fixtures', () => expect(fixtures.length).toBeGreaterThan(0))

  for (const fx of fixtures) {
    const inp = fx['input'] as { label: string; text: string; max_chars: number }
    const exp = fx['expected'] as { passages: string[] }
    it(fx['description'] as string, () => {
      expect(splitPassages(inp.label, inp.text, Number(inp.max_chars))).toEqual(
        exp.passages,
      )
    })
  }
})

// ── read_aliases ──────────────────────────────────────────────────────────────
//
// Compared as parsed JSON. Each name is kept as written: how two names compare is the CLI's.

describe('parity: read_aliases', () => {
  const fixtures = loadFixtures('read_aliases')
  it('has fixtures', () => expect(fixtures.length).toBeGreaterThan(0))

  for (const fx of fixtures) {
    const inp = fx['input'] as Record<string, unknown>
    const exp = fx['expected'] as Record<string, string>
    it(fx['description'] as string, () => {
      if (!Array.isArray(inp['alias_properties'])) {
        throw new Error('[input] declares no `alias_properties`')
      }
      const got = readAliases(
        parseInstance(inp['content'] as string),
        inp['alias_properties'] as string[],
      )
      expect(got).toEqual(JSON.parse(exp['aliases']))
    })
  }
})

// ── read_step_contract ────────────────────────────────────────────────────────
//
// The environment is a table in the fixture, and the lookup reads it. A fixture expects either
// the contract as JSON or the refusal's words.

describe('parity: read_step_contract', () => {
  const fixtures = loadFixtures('read_step_contract')
  it('has fixtures', () => expect(fixtures.length).toBeGreaterThan(0))

  for (const fx of fixtures) {
    const env = (fx['input'] as Record<string, unknown>)['env'] as Record<string, string>
    const exp = fx['expected'] as Record<string, string>
    it(fx['description'] as string, () => {
      const lookup = (name: string) => env[name]
      if ('contract' in exp) {
        expect(stepContractToJson(readStepContract(lookup))).toEqual(JSON.parse(exp['contract']))
      } else {
        expect(() => readStepContract(lookup)).toThrow(exp['error'])
      }
    })
  }
})
