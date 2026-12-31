import { resolve } from 'node:path';
import { REPO_BASE } from '../../content/docs-source';
import { getCollection } from 'astro:content';
import type { APIRoute } from 'astro';
import { BRANCH, REPO_URL } from '../../content/docs-loader';
import { buildPreviews, type Preview } from '../../content/previews';

export async function getStaticPaths() {
  const paths = (await getCollection('docs')).flatMap(page =>
    (page.rendered?.metadata?.previews as string[] | undefined) ?? []);
  const previews = buildPreviews(resolve(REPO_BASE), paths, `${REPO_URL}/blob/${BRANCH}/`);
  return Array.from(previews, ([id, preview]) => ({ params: { id }, props: { preview } }));
}

export const GET: APIRoute<{ preview: Preview }> = ({ props }) => Response.json(props.preview);
