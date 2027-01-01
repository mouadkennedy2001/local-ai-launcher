#!/usr/bin/env node
// Downloads the exact Google Fonts woff2 subsets used by the offline desktop UI
// into ui/fonts/. Run once when preparing a release (or after changing fonts).

import { mkdir, writeFile } from 'node:fs/promises';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const OUT = resolve(ROOT, 'ui/fonts');
const UA = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36';

const TARGETS = [
  {
    family: 'IBM Plex Sans Arabic',
    query: 'IBM+Plex+Sans+Arabic:wght@400;500;600;700',
    subset: 'arabic',
    prefix: 'IBMPlexSansArabic',
    weights: { 400: 'Regular', 500: 'Medium', 600: 'SemiBold', 700: 'Bold' },
  },
  {
    family: 'Inter',
    query: 'Inter:wght@400;500;600;700',
    subset: 'latin',
    prefix: 'Inter',
    weights: { 400: 'Regular', 500: 'Medium', 600: 'SemiBold', 700: 'Bold' },
  },
  {
    family: 'JetBrains Mono',
    query: 'JetBrains+Mono:wght@400',
    subset: 'latin',
    prefix: 'JetBrainsMono',
    weights: { 400: 'Regular' },
  },
];

async function fetchCss(query) {
  const url = `https://fonts.googleapis.com/css2?family=${query}&display=swap`;
  const res = await fetch(url, { headers: { 'User-Agent': UA } });
  if (!res.ok) throw new Error(`Google Fonts CSS ${res.status}: ${url}`);
  return res.text();
}

async function main() {
  await mkdir(OUT, { recursive: true });
  let count = 0;
  for (const target of TARGETS) {
    const css = await fetchCss(target.query);
    const blockRe = /\/\*\s*([a-z-]+)\s*\*\/\s*@font-face\s*\{([^}]*)\}/g;
    const byUrl = new Map();
    let m;
    while ((m = blockRe.exec(css)) !== null) {
      const [, subset, body] = m;
      if (subset !== target.subset) continue;
      const weight = Number(body.match(/font-weight:\s*(\d+)/)?.[1]);
      const url = body.match(/src:\s*url\(([^)]+)\)/)?.[1];
      if (!target.weights[weight] || !url) continue;
      if (!byUrl.has(url)) byUrl.set(url, []);
      byUrl.get(url).push(weight);
    }
    // Google Fonts serves variable fonts as a single URL for every weight.
    const variable = byUrl.size === 1 && Object.keys(target.weights).length > 1;
    for (const [url, weights] of byUrl) {
      const label = variable ? 'Variable' : target.weights[weights[0]];
      const file = resolve(OUT, `${target.prefix}-${label}.woff2`);
      const res = await fetch(url, { headers: { 'User-Agent': UA } });
      if (!res.ok) throw new Error(`Download ${res.status}: ${url}`);
      const bytes = Buffer.from(await res.arrayBuffer());
      await writeFile(file, bytes);
      console.log(`${target.prefix}-${label}.woff2 (${bytes.length} bytes)`);
      count++;
    }
  }
  console.log(`Bundled ${count} offline font files into ${OUT}`);
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
