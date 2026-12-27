import recordings from './replays.json' with { type: 'json' };

const exercises = {
  evidence: ['new-evidence', 'Replay the correction', 'Choose a Git checkpoint. When does Low flow catch up with the register?'],
  citations: ['across-repositories', 'Replay the citation check', 'Follow the same quote through five MCP checks. Which change blocks it?'],
  audience: ['trace-a-claim', 'Test the memo’s audience', 'Choose a request to compare its reach with the evidence that still matches.'],
  trace: ['trace-a-claim', 'Compare the two readings', 'Switch between the original and revised memo. Which source stays the same?'],
} as const;

// Lab output is text, never markup. Only the fixed exercise keys enter attributes.
function text(value: string) {
  return value.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
}

function replay(key: keyof typeof exercises) {
  const [, title, prompt] = exercises[key];
  const name = 'replay-' + key;
  const results: string[] = [];
  const cases = recordings[key].map(({ label, note, rows }, i) => {
    const panel = name + '-' + i;
    const fields = rows.map(([term, value]) =>
      `<dt>${text(term)}</dt><dd>${text(value)}</dd>`).join('');
    results.push(`<div id="${panel}" class="replay-result" role="group" tabindex="0"
      aria-labelledby="${panel}-label" aria-describedby="${panel}-note">
      <strong id="${panel}-note">${text(note)}</strong><dl>${fields}</dl>
    </div>`);
    return `<label><input type="radio" name="${name}" aria-controls="${panel}"${i === 0 ? ' checked' : ''}
      aria-describedby="${panel}-note">
      <span id="${panel}-label">${i + 1} · ${text(label)}</span></label>`;
  });
  return `<fieldset class="guide-replay" id="${name}" aria-describedby="${name}-prompt" data-pagefind-ignore>
    <legend>${title}</legend><small>Recorded replay · ${text(recordings.version)}</small>
    <p id="${name}-prompt">${prompt} Use the arrow keys to change your selection, then Tab to reach the result.</p>
    <div class="replay-choices">${cases.join('')}${results.join('')}</div></fieldset>`;
}

export function addReplays(id: string, html: string) {
  for (const key of Object.keys(exercises) as (keyof typeof exercises)[]) {
    if (exercises[key][0] !== id) continue;
    const marker = `<!-- replay: ${key} -->`;
    if (html.split(marker).length !== 2) throw new Error(`${id} needs one ${marker}`);
    html = html.replace(marker, () => replay(key));
  }
  return html;
}
