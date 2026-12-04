import { readFileSync, readdirSync, existsSync } from 'node:fs'
import { join, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'
import { parse } from 'smol-toml'
import { describe, it, expect } from 'vitest'
import { gdpExpenditure, priceElasticity, opportunityCost, deflate } from '../src/index.ts'

const __filename = fileURLToPath(import.meta.url)
const __dirname = dirname(__filename)
const FIXTURES_DIR = join(__dirname, '../../../parity/fixtures')

function loadFixtures(fn: string): Record<string, unknown>[] {
  const dir = join(FIXTURES_DIR, fn)
  if (!existsSync(dir)) return []
  return readdirSync(dir)
    .filter(f => f.endsWith('.toml'))
    .sort()
    .map(f => parse(readFileSync(join(dir, f), 'utf8')) as Record<string, unknown>)
}

describe('parity: economics.gdp_expenditure', () => {
  const fixtures = loadFixtures('economics.gdp_expenditure')
  it('has fixtures', () => expect(fixtures.length).toBeGreaterThan(0))
  for (const fx of fixtures) {
    const inp = fx['input'] as Record<string, number>
    const exp = fx['expected'] as Record<string, number>
    it(fx['description'] as string, () => {
      expect(gdpExpenditure(inp['c'], inp['i'], inp['g'], inp['nx'])).toBe(exp['gdp'])
    })
  }
})

describe('parity: economics.price_elasticity', () => {
  const fixtures = loadFixtures('economics.price_elasticity')
  it('has fixtures', () => expect(fixtures.length).toBeGreaterThan(0))
  for (const fx of fixtures) {
    const inp = fx['input'] as Record<string, number>
    const exp = fx['expected'] as Record<string, number>
    it(fx['description'] as string, () => {
      expect(priceElasticity(inp['pct_qty_change'], inp['pct_price_change'])).toBe(exp['elasticity'])
    })
  }
})

describe('parity: economics.opportunity_cost', () => {
  const fixtures = loadFixtures('economics.opportunity_cost')
  it('has fixtures', () => expect(fixtures.length).toBeGreaterThan(0))
  for (const fx of fixtures) {
    const inp = fx['input'] as Record<string, number>
    const exp = fx['expected'] as Record<string, number>
    it(fx['description'] as string, () => {
      expect(opportunityCost(inp['foregone'], inp['chosen'])).toBe(exp['cost'])
    })
  }
})

describe('parity: economics.deflate', () => {
  const fixtures = loadFixtures('economics.deflate')
  it('has fixtures', () => expect(fixtures.length).toBeGreaterThan(0))
  for (const fx of fixtures) {
    const inp = fx['input'] as Record<string, number>
    const exp = fx['expected'] as Record<string, number>
    it(fx['description'] as string, () => {
      expect(deflate(inp['nominal'], inp['period_index'], inp['base_index'])).toBe(exp['real'])
    })
  }
})
