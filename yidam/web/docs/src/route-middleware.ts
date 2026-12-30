import { defineRouteMiddleware, type StarlightRouteData } from '@astrojs/starlight/route-data';

export const sections = ['Guides', 'Reference', 'RFCs', 'Research'];

type Sidebar = StarlightRouteData['sidebar'];

declare global {
  namespace App {
    interface Locals {
      docsNavigation: Sidebar;
      searchKind: string;
    }
  }
}

function activePath(entries: Sidebar): string[] | undefined {
  for (const entry of entries) {
    if (entry.type === 'link') {
      if (entry.isCurrent) return [];
    } else {
      const path = activePath(entry.entries);
      if (path) return [entry.label, ...path];
    }
  }
}

// Keep the full navigation for the header, related links and search metadata.
// Only Starlight's local sidebar and its previous/next links are scoped.
export const onRequest = defineRouteMiddleware(({ locals }) => {
  const route = locals.starlightRoute;
  const navigation = locals.docsNavigation = route.sidebar;
  const [section, subgroup] = activePath(navigation) ?? [];
  locals.searchKind = section === 'Guides' && subgroup
    ? subgroup === 'Walkthroughs' ? 'Walkthrough' : subgroup
    : section ?? 'Documentation';

  if (!sections.includes(section)) return;
  const group = navigation.find(item => item.type === 'group' && item.label === section);
  if (group?.type !== 'group') return;
  route.sidebar = group.entries.map(entry =>
    entry.type === 'group' ? { ...entry, collapsed: false } : entry
  );

  function includesPage(entries: Sidebar, href: string): boolean {
    return entries.some(item => item.type === 'link' ? item.href === href : includesPage(item.entries, href));
  }
  for (const direction of ['prev', 'next'] as const) {
    const link = route.pagination[direction];
    if (link && !includesPage(route.sidebar, link.href)) route.pagination[direction] = undefined;
  }
});
