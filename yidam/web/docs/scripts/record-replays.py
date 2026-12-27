"""Refresh the static guide fixtures from the two checked labs. Run with yidam on PATH."""
import json
from pathlib import Path
import subprocess
import sys

SITE = Path(__file__).resolve().parents[1]
ROOT = SITE.parents[2]


def run(*args, cwd=ROOT):
    return subprocess.check_output(args, cwd=cwd, text=True).strip()


def lab(script, *args):
    output = run(sys.executable, ROOT / 'scripts' / script, *args)
    directory = next(line.split(': ', 1)[1] for line in output.splitlines()
                     if line.startswith('Lab directory: '))
    print(f'{script} recorded in {directory}')
    return Path(directory)


def show(repo, ref, path):
    return run('git', 'show', f'{ref}:{path}', cwd=repo)


def evidence(repo):
    for ref, note in [
        ('settled', 'The two-period instruction relies on the original register.'),
        ('source-changed', 'The register changed. The catalog still points to the first edition.'),
        ('repinned', 'The new pin exposes a direct citation that needs review.'),
        ('gage-revised', 'The gage is current. Low flow still carries the withdrawn premise.'),
        ('claim-revised', 'The comparison is gone. Two evaluation questions still assume two periods.'),
        ('reviewed', 'The questions have been revised. Git retains the original register and review.'),
    ]:
        commit = run('git', 'rev-parse', ref, cwd=repo)
        pin = show(repo, ref, '.yidam/catalog/station-register.md').split('commit: ')[1][:8]
        gage = show(repo, ref, '.yidam/corpus/gage/canyon-outlet.yml')
        low = show(repo, ref, '.yidam/corpus/concept/low-flow.yml')
        yield dict(label=ref, note=note, rows=[
            ['Commit · catalog pin', f'{commit[:8]} · {pin}'],
            ['Station register', show(repo, ref, 'register.txt')],
            ['Canyon Outlet', gage.split('\n\n')[1].strip()],
            ['Low flow', low.split('\nproperties:')[0].split('\n\n')[-1].strip()],
        ])


def report(repo, name):
    return json.loads((repo / f'{name}.json').read_text())


def citations(repo):
    for name, label, note in [
        ('first-read', 'First read', 'The quote is accurate even though the agent disputes it.'),
        ('upstream-moved', 'Upstream moves', 'The registry published edition 2. Analysis still has edition 1.'),
        ('notice', 'Install notice', 'The quote survives the revision. Read the notice before resolving the question.'),
        ('correction', 'Install correction', 'The quote has disappeared. Reassess the conclusion.'),
        ('reviewed', 'Review', 'Both records now agree. The question retains both commit IDs.'),
    ]:
        item = report(repo, name)
        cite = item['citation']
        pin = item['dependencies'][0]['pin']
        node = show(repo / 'registry', pin, '.yidam/corpus/gage/canyon-outlet.yml')
        findings = [f"{f['severity']} / {f['check']}" for f in item['findings']]
        yield dict(label=label, note=note, rows=[
            [f'Installed text · {pin[:8]}', node.split('description: |')[1].split('links:')[0].strip()],
            [f"Quoted span · {cite['commit'][:8]}", cite['span']],
            [f"holds = {item['holds']} · gates = {item['gates']}".lower(), ' · '.join(findings) or 'Clean'],
        ])


def audience(repo):
    for label, name in [('Request', 'request-only'), ('Public advice', 'public-trial'),
                        ('Attributed advice', 'original-memo'), ('Add uncertainty', 'open-trial'),
                        ('Internal', 'internal-trial'), ('Broken quote', 'stale-memo')]:
        item = report(repo, name)['derivations'][0]
        errors = [f['check'] for f in item['findings'] if f['severity'] == 'error']
        verdict = 'Blocked · ' + ', '.join(errors) if errors else 'Passed'
        if name == 'stale-memo':
            verdict += '. Only the request still matched. The recommendation failed.'
        yield dict(label=label, note=verdict, rows=[
            ['Requested reach · reported tier', f"{item['reach']} · {item['tier']}"],
            *[[s['standing'] or 'Missing span', s['span']] for s in item['spans']],
        ])


def trace(repo):
    for ref, label in [('flagged', 'Before'), ('excluded', 'After')]:
        item = report(repo, ref + '-trace')
        brief, analysis, registry = item['steps']
        rows = [
            [f"Briefing · {brief['commit'][:8]}", item['memo'].splitlines()[0].removeprefix('claim: ')],
            [f"Analysis · {analysis['commit'][:8]}", analysis['node'].split('\n\n')[-1].split('\nlinks:')[0].strip()],
            [f"Registry · {registry['commit'][:8]}", registry['log'].splitlines()[-1]],
            ['Installation log', analysis['log'].splitlines()[-1]],
        ]
        yield dict(label=label, note=('The installation log disputes the registry.' if ref == 'flagged'
                                      else 'The corrected registry agrees with the installation log.'), rows=rows)


if __name__ == '__main__':
    version = run('yidam', '--version').split(' [')[0]
    history = lab('evidence-lab.py')
    chain = lab('citation-lab.py', '--chain')
    data = dict(version=version, evidence=list(evidence(history)), citations=list(citations(chain)),
                audience=list(audience(chain)), trace=list(trace(chain)))
    (SITE / 'src/content/replays.json').write_text(json.dumps(data, indent=2, ensure_ascii=False) + '\n')
