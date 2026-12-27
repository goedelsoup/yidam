// External SVGs cannot inherit Starlight's CSS. Embed only the light theme roles
// used by each figure, so the SVG and its Markdown fallback share one paper ground.
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import sharp from 'sharp';

const dir = new URL('../public/diagrams/', import.meta.url);
const design = new URL('../../../design/', import.meta.url);
const read = (url) => readFileSync(url, 'utf8');
const tokens = new Map();
for (const [, path] of read(new URL('tokens.css', design)).matchAll(/@import "([^"]+)"/g)) {
  const css = read(new URL(path, design)).replace(/\/\*[\s\S]*?\*\//g, '');
  for (const [, block] of css.matchAll(/:root\s*\{([^}]+)\}/g)) {
    for (const [, name, value] of block.matchAll(/--([\w-]+):\s*([^;]+);/g)) {
      if (!tokens.has(name)) tokens.set(name, value.trim());
    }
  }
}

function resolve(name) {
  const value = tokens.get(name);
  if (!value) throw new Error(`Unknown design token --${name}`);
  return value.replace(/var\(--([\w-]+)\)/g, (_, ref) => resolve(ref));
}

function style(svg) {
  const rules = new Set();
  for (const [, classes] of svg.matchAll(/class="([^"]+)"/g)) {
    for (const role of classes.split(/\s+/)) {
      const [, property, token] = /^(fill|stroke|font)-(.+)$/.exec(role) ?? [];
      const font = property === 'font';
      rules.add(`.${role}{${font ? 'font-family' : property}:${resolve(font ? role : token)}}`);
    }
  }
  const css = [...rules].sort().join('\n    ');
  return svg.replace(/<style>[^<]*<\/style>/, `<style>\n    ${css}\n  </style>`);
}

const check = process.argv.includes('--check');
for (const file of readdirSync(dir).filter((name) => name.endsWith('.svg'))) {
  const url = new URL(file, dir);
  const original = read(url);
  const svg = style(original);
  if (!svg.includes('<style>') || (check && original !== svg)) {
    throw new Error(`${file} needs an embedded <style> block and npm run diagrams`);
  }
  if (check) continue;
  if (original !== svg) writeFileSync(url, svg);
  const png = fileURLToPath(new URL(file.replace(/\.svg$/, '.png'), dir));
  await sharp(Buffer.from(svg), { density: 144 }).png({ compressionLevel: 9 }).toFile(png);
}
