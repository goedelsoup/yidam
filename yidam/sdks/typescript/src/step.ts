/**
 * The step contract: the names `yidam run` hands a step, and what each one holds.
 *
 * A step is invoked standing in its input tree, with four names always set and two set only
 * when its `reads` cover what they describe. This module is that contract as a type, so a
 * consumer that launches, inspects or customizes a step reads it the way the CLI writes it.
 *
 * It reads no environment. `readStepContract` is handed a lookup: `(n) => process.env[n]` at
 * the edge, or a runner's own map. Nothing here creates a directory either.
 *
 * A calculator imports the prelude kit, not this. Its input state is the digest of what its
 * `reads` admit, and an installed package is outside it (RFC-0056 §2.4). The kit and this
 * module refuse a missing name in the same words.
 */
import { trim } from './text.ts'

export const IN = 'YIDAM_IN'
export const OUT = 'YIDAM_OUT'
export const STEP = 'YIDAM_STEP'
export const INPUT_COMMIT = 'YIDAM_INPUT_COMMIT'
export const GRAPH = 'YIDAM_GRAPH'
export const TABLES = 'YIDAM_TABLES'

/** Every name in the contract: the four always set, then the two that may be absent. */
export const NAMES = [IN, OUT, STEP, INPUT_COMMIT, GRAPH, TABLES] as const

/** Where a calculator writes, under `OUT`. */
export const COMPUTED = '.yidam/computed'

const WHAT: Record<string, string> = {
  [IN]: 'input tree',
  [OUT]: 'output tree',
  [STEP]: 'step name',
  [INPUT_COMMIT]: 'input commit',
}

/** A name the contract always sets, found unset or blank. */
export class MissingName extends Error {
  readonly contractName: string

  constructor(name: string) {
    super(`no ${WHAT[name]}: $${name} is unset. Is this step running under \`yidam run\`?`)
    this.name = 'MissingName'
    this.contractName = name
  }
}

/** The contract as one step was handed it. */
export interface StepContract {
  inputDir: string
  outputDir: string
  step: string
  inputCommit: string
  graph: string | null
  tables: string | null
}

function present(value: string | undefined | null): string | null {
  return value !== undefined && value !== null && trim(value) !== '' ? value : null
}

/**
 * Read the contract through `lookup`. The first of the four always-set names that is unset or
 * blank, in `NAMES` order, throws `MissingName`. A blank `GRAPH` or `TABLES` is absent. Every
 * value is kept as it was set.
 */
export function readStepContract(
  lookup: (name: string) => string | undefined | null,
): StepContract {
  const required = (name: string): string => {
    const value = present(lookup(name))
    if (value === null) throw new MissingName(name)
    return value
  }
  return {
    inputDir: required(IN),
    outputDir: required(OUT),
    step: required(STEP),
    inputCommit: required(INPUT_COMMIT),
    graph: present(lookup(GRAPH)),
    tables: present(lookup(TABLES)),
  }
}

/** `COMPUTED` under the output tree, joined with `/`. Nothing is created. */
export function computedDir(contract: StepContract): string {
  return `${contract.outputDir.replace(/\/+$/, '')}/${COMPUTED}`
}

/** The JSON form the parity fixtures compare. */
export function stepContractToJson(contract: StepContract): Record<string, string | null> {
  return {
    input_dir: contract.inputDir,
    output_dir: contract.outputDir,
    step: contract.step,
    input_commit: contract.inputCommit,
    graph: contract.graph,
    tables: contract.tables,
    computed_dir: computedDir(contract),
  }
}
