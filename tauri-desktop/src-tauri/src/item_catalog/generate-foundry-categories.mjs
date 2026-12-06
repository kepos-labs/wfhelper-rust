// Usage: node generate-foundry-categories.mjs <unpacked WFCD 1.1276.6> <unpacked PEP 0.6.8>
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const [wfcd, pep] = process.argv.slice(2);
if (!wfcd || !pep) throw new Error('Provide the unpacked WFCD Items and Public Export Plus directories.');
const load = (root, path) => JSON.parse(readFileSync(join(root, path), 'utf8'));
if (load(wfcd, 'package.json').version !== '1.1276.6' || load(pep, 'package.json').version !== '0.6.8') {
  throw new Error('Unexpected public catalog versions.');
}

const categories = {
  Warframes: 'Warframe',
  Primary: 'Primary',
  Secondary: 'Secondary',
  Melee: 'Melee',
  Archwing: 'Archwing',
  'Arch-Gun': 'Archwing',
  'Arch-Melee': 'Archwing',
  Sentinels: 'Companion',
  SentinelWeapons: 'Companion',
  Pets: 'Companion',
  Gear: 'Gear',
  Skins: 'Appearance',
};
const pepKinds = {
  Suits: 'Warframe',
  MechSuits: 'Warframe',
  LongGuns: 'Primary',
  Pistols: 'Secondary',
  Melee: 'Melee',
  SpaceSuits: 'Archwing',
  SpaceGuns: 'Archwing',
  SpaceMelee: 'Archwing',
  Sentinels: 'Companion',
  SentinelWeapons: 'Companion',
  KubrowPets: 'Companion',
  MoaPets: 'Modular',
  OperatorAmps: 'Modular',
};
const direct = new Map();
const parents = new Map();
const put = (map, id, type) => {
  if (typeof id !== 'string' || !id.startsWith('/Lotus/')) return;
  if (!map.has(id)) map.set(id, new Set());
  map.get(id).add(type);
};
const unique = (map, id) => {
  const values = map.get(id);
  return values?.size === 1 ? values.values().next().value : null;
};
for (const [file, type] of Object.entries(categories)) {
  for (const item of load(wfcd, 'data/json/' + file + '.json')) {
    put(direct, item.uniqueName, type);
    for (const part of item.components ?? []) {
      if (part.uniqueName?.startsWith('/Lotus/Types/Recipes/')) put(parents, part.uniqueName, type);
    }
  }
}

const native = new Map();
for (const file of ['Warframes', 'Weapons', 'Sentinels', 'Gear', 'Customs', 'Resources']) {
  for (const [id, row] of Object.entries(load(pep, 'Export' + file + '.json'))) {
    const category = pepKinds[row.productCategory] ?? ({ Gear: 'Gear', Customs: 'Appearance' })[file];
    if (category) put(native, id, category);
  }
}

// The upstream classification resolves modular and pet identifiers before slot
// data, since an Amp component can be declared as a pistol in a public export.
function exceptionalCategory(id) {
  if (!id) return null;
  if (/\/(?:kdrives|zaws|kitguns|hoverboard|moapets|operatoramplifiers?)\/|\/(?:infkitgun|modularmelee|sumodular)[a-z0-9]*\//i.test(id)) return 'Modular';
  if (/\/(?:pets|zanukapets|creaturepets|catbrowpets|kubrowpets|sentinels)\//i.test(id)) return 'Companion';
  return null;
}

const projected = new Map();
for (const [id, recipe] of Object.entries(load(pep, 'ExportRecipes.json'))) {
  const product = recipe.resultType;
  const category = exceptionalCategory(product) ?? exceptionalCategory(id)
    ?? unique(direct, product) ?? unique(native, product) ?? unique(parents, product)
    ?? unique(parents, id);
  if (!category) continue;
  put(projected, id, category);
  put(projected, product, category);
}

const rows = [...projected.keys()].sort().flatMap(id => {
  const category = unique(projected, id);
  return category ? [id + '\t' + category] : [];
});
const output = rows.join('\n') + '\n';
writeFileSync(new URL('./foundry-categories.tsv', import.meta.url), output);
console.log(rows.length + ' exact IDs, ' + Buffer.byteLength(output) + ' bytes');