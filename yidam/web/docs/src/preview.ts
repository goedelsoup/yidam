import type { Preview } from './content/previews';

function element<K extends keyof HTMLElementTagNameMap>(tag: K, text = '') {
  const el = document.createElement(tag);
  el.textContent = text;
  return el;
}

function render(content: HTMLElement, preview: Preview) {
  // Only the build's Markdown output is HTML. All YAML fields are text.
  content.innerHTML = preview.description;
  for (const section of preview.sections) {
    const list = element('dl');
    for (const row of section.rows) {
      const pair = element('div');
      const value = element('dd');
      if (row.href) {
        const link = element('a', row.value);
        link.href = row.href;
        if (row.id) link.dataset.yidamPreview = row.id;
        value.append(link);
      } else {
        value.textContent = row.value;
      }
      if (row.note) value.append(element('small', row.note));
      if (preview.kind === 'node' && row.name === 'instance-of' && row.id) {
        const instance = element('small', 'Instance of ');
        instance.append(...value.childNodes);
        content.prepend(instance);
        continue;
      }
      pair.append(element('dt', row.name.replaceAll('_', ' ')), value);
      list.append(pair);
    }
    if (list.childElementCount) content.append(element('h3', section.title), list);
  }
  content.insertAdjacentHTML('beforeend', preview.notes);
}

type Visit = { id: string; href: string; scroll: number; focus?: string; data?: Preview };

export function setupPreview(dialog: HTMLDialogElement) {
  if (!dialog?.showModal) return;
  const back = dialog.querySelector<HTMLButtonElement>('[data-back]')!;
  const article = dialog.querySelector('article')!;
  const title = article.querySelector('h2')!;
  const content = article.querySelector('div')!;
  const github = dialog.querySelector('footer a') as HTMLAnchorElement;
  const kind = dialog.querySelector('header strong')!;
  const corpus = dialog.querySelector('header span')!;
  const path = dialog.querySelector('footer code')!;
  const visits: Visit[] = [];
  const base = import.meta.env.BASE_URL.replace(/\/$/, '');
  let request: AbortController | undefined;

  async function show(visit: Visit) {
    request?.abort();
    const controller = new AbortController();
    request = controller;
    github.href = visit.href;
    back.hidden = visits.length < 2;
    title.textContent = 'Loading preview…';
    kind.textContent = corpus.textContent = path.textContent = '';
    content.replaceChildren();
    if (!dialog.open) dialog.showModal();
    title.focus();
    try {
      if (!visit.data) {
        const response = await fetch(`${base}/previews/${visit.id}.json`, { signal: controller.signal });
        if (!response.ok) throw new Error(response.statusText);
        visit.data = await response.json() as Preview;
      }
      if (controller.signal.aborted) return;
      const data = visit.data;
      dialog.dataset.kind = data.kind;
      kind.textContent = { node: '◇ Node', class: '▦ Class', source: '▤ Source' }[data.kind];
      corpus.textContent = data.corpus;
      title.textContent = data.title;
      path.textContent = data.path;
      render(content, data);
      article.scrollTop = visit.scroll;
      if (visit.focus) {
        content.querySelector<HTMLAnchorElement>(`[data-yidam-preview="${visit.focus}"]`)?.focus({ preventScroll: true });
      }
    } catch {
      if (controller.signal.aborted) return;
      title.textContent = 'Preview unavailable';
      content.textContent = 'You can still read this file on GitHub.';
    }
  }

  document.addEventListener('click', event => {
    if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    const link = event.target instanceof Element && event.target.closest<HTMLAnchorElement>('a[data-yidam-preview]');
    if (!link || !link.dataset.yidamPreview) return;
    event.preventDefault();
    const id = link.dataset.yidamPreview;
    const current = visits.at(-1);
    if (current) {
      current.scroll = article.scrollTop;
      current.focus = id;
    }
    const visit = { id, href: link.href, scroll: 0 };
    visits.push(visit);
    void show(visit);
  });
  back.onclick = () => {
    visits.pop();
    void show(visits.at(-1)!);
  };
  dialog.querySelector<HTMLButtonElement>('[data-close]')!.onclick = () => dialog.close();
  dialog.onclose = () => {
    request?.abort();
    visits.length = 0;
  };
  dialog.onclick = event => {
    if (event.target !== dialog) return;
    const box = dialog.getBoundingClientRect();
    if (event.clientX < box.left || event.clientX > box.right || event.clientY < box.top || event.clientY > box.bottom) dialog.close();
  };
}
