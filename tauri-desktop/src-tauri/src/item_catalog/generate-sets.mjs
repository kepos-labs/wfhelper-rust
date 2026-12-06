// Usage: node generate-sets.mjs <unpacked WFCD 1.1276.6 root> <unpacked PEP 0.6.8 root>
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const [root, pep] = process.argv.slice(2);
if (!root || !pep) throw new Error('Provide the unpacked @wfcd/items and Public Export Plus directories.');
const json = (path) => JSON.parse(readFileSync(join(root, path), 'utf8'));
if (json('package.json').version !== '1.1276.6') throw new Error('Unexpected WFCD version');
const pepJson = (file) => JSON.parse(readFileSync(join(pep, file), 'utf8'));
if (pepJson('package.json').version !== '0.6.8') throw new Error('Unexpected PEP version');
const recipes = pepJson('ExportRecipes.json');

const categories = [
  'Warframes', 'Primary', 'Secondary', 'Melee', 'Archwing', 'Arch-Gun',
  'Arch-Melee', 'Sentinels', 'SentinelWeapons',
];
const components = new Map(json('data/json/Components.json').map((item) => [item.uniqueName, item]));
const sets = new Map();
for (const category of categories) {
  for (const root of json(`data/json/${category}.json`)) {
    if (!root.isPrime || !root.uniqueName?.startsWith('/Lotus/') || !Array.isArray(root.components)) continue;
    const parts = new Map();
    for (const part of root.components) {
      const path = part.uniqueName;
      if (!path?.includes('/Types/Recipes/')) continue;
      const aliases = [...new Set([path, path.replace(/Blueprint$/, 'Component'),
        path.replace(/Component$/, 'Blueprint'), `${path}Blueprint`])];
      const tradeable = aliases.filter((id) => components.get(id)?.tradable === true);
      if (tradeable.length !== 1) throw new Error(`Ambiguous tradable part: ${path}`);
      if (!Number.isSafeInteger(part.itemCount) || part.itemCount < 1) {
        throw new Error(`Invalid requirement quantity: ${path}`);
      }
      const [marketComponent] = tradeable;
      const blueprint = marketComponent.replace(/Component$/, 'Blueprint');
      const id = recipes[blueprint]?.resultType === marketComponent ? blueprint : marketComponent;
      parts.set(id, (parts.get(id) ?? 0) + part.itemCount);
    }
    if (parts.size >= 2) {
      sets.set(root.uniqueName, [root.uniqueName, category, [...parts]]);
    }
  }
}

const data = '[\n' + [...sets.keys()].sort().map((id) => JSON.stringify(sets.get(id))).join(',\n') + '\n]\n';
writeFileSync(new URL('./prime-sets.json', import.meta.url), data);
console.log(`${sets.size} sets, ${Buffer.byteLength(data)} UTF-8 bytes`);
