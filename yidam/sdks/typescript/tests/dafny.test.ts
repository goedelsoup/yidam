import { readFileSync } from 'node:fs'
import { expect, it } from 'vitest'
import { classifyCommit, isRecognizedVerb } from '../src/git.ts'
import { parseMarkers, scanMarkers, updateRegen } from '../src/markers.ts'

const cases = JSON.parse(readFileSync(new URL('../../parity/dafny.json', import.meta.url), 'utf8'))

for (const { verb, kind, recognized } of cases.commits) {
  it(`Dafny commit: ${verb}: example`, () => {
    const event = classifyCommit('abc', `${verb}: example`)
    expect(event.verb).toBe(verb)
    expect(event.kind).toBe(kind)
    expect(isRecognizedVerb(verb)).toBe(recognized)
  })
}

for (const { source, markers, malformed, regen } of cases.scans) {
  it(`Dafny scan: ${JSON.stringify(source)}`, () => {
    const scan = scanMarkers(source)
    expect(parseMarkers(source)).toEqual(markers)
    expect(scan.markers).toEqual(markers)
    expect(scan.malformed.map(({ command, line, fault }) => ({ command, line, fault })))
      .toEqual(malformed)
    // Convert UTF-16 offsets to code points in the original document.
    const points = (offset: number) => Array.from(source.slice(0, offset)).length
    expect(scan.regen.map(({ command, inline, open, body, close }) => ({
      command, inline, open: points(open), body: points(body), close: points(close),
    }))).toEqual(regen)
  })
}

for (const { source, command, replacement, result } of cases.updates) {
  it(`Dafny update: ${command} in ${JSON.stringify(source)}`, () => {
    expect(updateRegen(source, command, replacement)).toBe(result)
  })
}
