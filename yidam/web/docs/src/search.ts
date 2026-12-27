interface Section {
  title: string;
  url: string;
  excerpt: string;
}
interface Page {
  url: string;
  meta: { title: string; kind?: string };
  excerpt: string;
  sub_results: Section[];
}
interface Hit { data(): Promise<Page> }
interface Pagefind {
  search(query: string, options: { filters: Record<string, string> }): Promise<{ results: Hit[] }>;
}

// Pagefind escapes angle brackets, and only those, in the text it cuts excerpts from.
// Splitting on its own <mark> tags first keeps a decoded tag from being read as one.
export function excerptParts(excerpt: string) {
  return excerpt.split(/<\/?mark>/).map(text => text.replaceAll('&lt;', '<').replaceAll('&gt;', '>'));
}

function renderPage(page: Page) {
  const item = document.createElement('li');
  const kind = document.createElement('small');
  kind.textContent = page.meta.kind ?? 'Documentation';
  const title = document.createElement('a');
  title.href = page.url;
  title.textContent = page.meta.title;
  item.append(kind, title);

  const sections = page.sub_results.filter(section => section.url.includes('#') && section.title !== page.meta.title);
  const excerpt = document.createElement('div');
  // Preserve Pagefind highlights without interpreting indexed text as HTML.
  excerptParts(sections[0]?.excerpt ?? page.excerpt).forEach((text, i) => {
    if (i % 2) {
      const mark = document.createElement('mark');
      mark.textContent = text;
      excerpt.append(mark);
    } else excerpt.append(text);
  });
  if (!sections.length) item.append(excerpt);
  const extra = document.createElement('details');
  const summary = document.createElement('summary');
  summary.textContent = `${sections.length - 2} more matching section${sections.length === 3 ? '' : 's'}`;
  extra.append(summary);
  sections.forEach((section, i) => {
    const link = document.createElement('a');
    link.href = section.url;
    link.textContent = section.title;
    (i < 2 ? item : extra).append(link);
    if (!i) item.append(excerpt);
  });
  if (sections.length > 2) item.append(extra);
  return item;
}

export function setupSearch(dialog: HTMLDialogElement, input: HTMLInputElement) {
  // Pagefind ships alongside each release. It resolves its index and result
  // URLs relative to the module, including on deeply nested pages.
  const moduleUrl = import.meta.env.BASE_URL.replace(/\/$/, '') + '/pagefind/pagefind.js';
  const list = dialog.querySelector('ol')!;
  const status = dialog.querySelector('p')!;
  const hint = status.textContent;
  const more = dialog.querySelector<HTMLButtonElement>('[data-more]')!;
  let generation = 0;
  let timer: number;

  function update() {
    const request = ++generation;
    window.clearTimeout(timer);
    list.replaceChildren();
    more.hidden = true;
    const query = input.value.trim();
    const kind = dialog.querySelector<HTMLInputElement>('input:checked')!.value;
    status.textContent = query ? 'Searching…' : hint;
    if (!query) return;

    timer = window.setTimeout(async () => {
      try {
        const index: Pagefind = await import(/* @vite-ignore */ moduleUrl);
        const filters: Record<string, string> = {};
        if (kind) filters.kind = kind;
        const { results } = await index.search(query, { filters });
        if (generation !== request) return;
        if (!results.length) {
          status.textContent = kind ? 'No matching pages. Try All docs or another term.' : 'No matching pages. Try a shorter term.';
          return;
        }
        async function showBatch() {
          more.disabled = true;
          try {
            const offset = list.childElementCount;
            const pages = await Promise.all(results.slice(offset, offset + 6).map(hit => hit.data()));
            if (generation !== request) return;
            const items = pages.map(renderPage);
            list.append(...items);
            more.hidden = list.childElementCount === results.length;
            status.textContent = `Showing ${list.childElementCount} of ${results.length} matching page${results.length === 1 ? '' : 's'}`;
            if (offset) items[0].querySelector('a')!.focus();
          } catch {
            if (generation === request) status.textContent = 'Could not load results. Check your connection and try again.';
          } finally {
            if (generation === request) more.disabled = false;
          }
        }
        more.onclick = showBatch;
        await showBatch();
      } catch {
        if (generation === request) status.textContent = 'Search is unavailable. Reload the page to try again.';
      }
    }, 150);
  }
  dialog.addEventListener('input', update);
  input.addEventListener('keydown', event => {
    if (event.isComposing) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      dialog.close();
      return;
    }
    const first = list.querySelector<HTMLAnchorElement>('li:first-child > a[href*="#"]') ?? list.querySelector('a');
    if (event.key === 'Enter') first?.click();
    if (event.key === 'ArrowDown') {
      event.preventDefault();
      first?.focus();
    }
  });
}
