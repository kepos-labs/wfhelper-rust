// Usage: node wiki_generate_items.mjs <unpacked @wfcd/items@1.1276.6 package> [unpacked PEP@0.6.8 package]
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const root = process.argv[2];
const read = (file) => JSON.parse(readFileSync(join(root, file), 'utf8'));
if (read('package.json').version !== '1.1276.6') throw Error('Expected @wfcd/items 1.1276.6');
const items = new Map();
for (const file of readdirSync(join(root, 'data/json')).filter((name) => name.endsWith('.json'))) {
  for (const item of read(`data/json/${file}`)) {
    if (item.uniqueName?.startsWith('/Lotus/') && item.name?.trim()) items.set(item.uniqueName, item);
  }
}
const rows = new Set();
const add = (name, id, parent = '') => {
  if (name && !/[\t\r\n]/.test(name)) rows.add([name.trim().toLowerCase(), id, parent].join('\t'));
};
for (const [id, item] of items) {
  if (item.name !== 'Blueprint') add(item.name, id);
  for (const component of item.components ?? []) {
    const name = items.get(component.uniqueName)?.name;
    if (name === 'Blueprint') {
      add(`${item.name} Blueprint`, component.uniqueName, id);
    } else if (name && component.uniqueName.startsWith('/Lotus/Types/Recipes/Weapons/WeaponParts/')) {
      if (!name.toLowerCase().startsWith(`${item.name.toLowerCase()} `)) {
        add(`${item.name} ${name}`, component.uniqueName);
      }
    }
  }
}
const sorted = [...rows].map((row) => Buffer.from(row)).sort(Buffer.compare);
writeFileSync(new URL('./wiki_items.tsv', import.meta.url), sorted.join('\n') + '\n');

const pep = process.argv[3];
if (pep) {
  const pepRead = (path) => JSON.parse(readFileSync(join(pep, path), 'utf8'));
  if (pepRead('package.json').version !== '0.6.8') throw Error('Expected Public Export Plus 0.6.8');
  const recipes = pepRead('ExportRecipes.json');
  const { syndicates } = JSON.parse(readFileSync(new URL('../../../src/data/syndicateRanks.json', import.meta.url)));
  const sacrifices = new Set(syndicates.flatMap(({ initiation, titles }) => [
    ...(initiation?.items ?? []), ...titles.flatMap(({ sacrifice }) => sacrifice?.items ?? []),
  ]).map(({ itemType }) => itemType));
  const parentCandidates = new Map();
  for (const [id, item] of items) {
    for (const component of item.components ?? []) {
      if (!component.uniqueName?.startsWith('/Lotus/Types/Recipes/Weapons/WeaponParts/')) continue;
      if (!parentCandidates.has(component.uniqueName)) parentCandidates.set(component.uniqueName, new Set());
      parentCandidates.get(component.uniqueName).add(id);
    }
  }
  const parents = new Map();
  for (const id of sacrifices) {
    const component = recipes[id]?.resultType ?? id;
    const candidates = parentCandidates.get(component);
    if (candidates?.size !== 1) continue;
    const [parent] = candidates;
    parents.set(id, parent);
    parents.set(component, parent);
  }
  const lines = [...parents].map(([id, parent]) => Buffer.from(id + '\t' + parent)).sort(Buffer.compare);
  writeFileSync(new URL('./syndicate_wiki_parents.tsv', import.meta.url), lines.join('\n') + '\n');
}
