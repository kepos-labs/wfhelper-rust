// Usage: node generate.mjs <unpacked PEP 0.6.8 root> <unpacked WFCD 1.1276.6 root> [--name-keys-only]
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const [pepRoot, wfcdRoot, mode] = process.argv.slice(2);
if (mode !== undefined && mode !== '--name-keys-only') throw new Error('Unknown generator mode');
if (!pepRoot || !wfcdRoot) {
  throw new Error('Provide the unpacked Public Export Plus and @wfcd/items package directories.');
}

const json = (root, path) => JSON.parse(readFileSync(join(root, path), 'utf8'));
const pepVersion = json(pepRoot, 'package.json').version;
const wfcdVersion = json(wfcdRoot, 'package.json').version;
if (pepVersion !== '0.6.8' || wfcdVersion !== '1.1276.6') {
  throw new Error(`Unexpected catalog versions: ${pepVersion} / ${wfcdVersion}`);
}

const french = json(pepRoot, 'dict.fr.json');
const english = json(pepRoot, 'dict.en.json');
const entries = new Map();
const validId = (id) => typeof id === 'string' && id.startsWith('/Lotus/');
const cleanName = (name) => typeof name === 'string' && !name.startsWith('/')
  ? name.trim().replace(/\s+/gu, ' ') : '';
const cleanDescription = (text) => cleanName(text)
  .replace(/<[^>]*>/gu, '').replace(/\s+/gu, ' ').trim();
const browseTexture = (path) => typeof path === 'string' && path.startsWith('/Lotus/') ? path : '';
const wfcdCategories = [
  'Arcanes', 'Arch-Gun', 'Arch-Melee', 'Archwing', 'Components', 'Fish', 'Gear',
  'Melee', 'Misc', 'Mods', 'Pets', 'Primary', 'Railjack', 'Relics', 'Resources',
  'Secondary', 'SentinelWeapons', 'Sentinels', 'Warframes',
];
const pepCategories = [
  'Warframes', 'Weapons', 'Sentinels', 'Resources', 'Keys', 'Gear', 'Arcanes',
  'Upgrades', 'Relics', 'RailjackWeapons', 'FusionBundles', 'Drones',
];

for (const category of wfcdCategories) {
  for (const item of json(wfcdRoot, `data/json/${category}.json`)) {
    if (!validId(item.uniqueName)) continue;
    entries.set(item.uniqueName, {
      name: cleanName(item.name), texture: '', image: item.imageName ?? '',
      description: cleanDescription(item.description),
    });
  }
}

for (const category of pepCategories) {
  for (const [id, item] of Object.entries(json(pepRoot, `Export${category}.json`))) {
    if (!validId(id)) continue;
    const previous = entries.get(id) ?? { name: '', texture: '', image: '' };
    const name = cleanName(french[item.name]) || previous.name || cleanName(english[item.name])
      || cleanName(item.name);
    const texture = browseTexture(item.icon) || previous.texture;
    const description = cleanDescription(french[item.description]) || previous.description
      || cleanDescription(english[item.description]) || cleanDescription(item.description);
    // Electron composes relic and recipe names separately. Never borrow a product key.
    const composed = category === 'Relics' && item.era && item.category;
    const nameKey = !composed && typeof item.name === 'string' && item.name.startsWith('/Lotus/Language/')
      ? item.name : null;
    entries.set(id, { ...previous, name, texture, description, nameKey });
  }
}

const blueprintProducts = [];
for (const [id, recipe] of Object.entries(json(pepRoot, 'ExportRecipes.json'))) {
  if (!validId(id)) continue;
  const previous = entries.get(id) ?? { name: '', texture: '', image: '' };
  const product = entries.get(recipe.resultType);
  if (product?.nameKey || (previous.name === 'Blueprint' && product?.name && product.name !== 'Blueprint')) {
    blueprintProducts.push([id, recipe.resultType].join('\t'));
  }
  entries.set(id, {
    name: previous.name || (product?.name ? `Schéma · ${product.name}` : ''),
    texture: browseTexture(recipe.icon) || previous.texture || product?.texture || '',
    image: previous.image || product?.image || '',
  });
}

const projected = [...entries]
  .filter(([, item]) => item.name || item.texture || item.image)
  .sort(([a], [b]) => a < b ? -1 : a > b ? 1 : 0);
const output = projected.map(([id, { name, texture, image }]) =>
  [id, name, texture, image].join('\t')).join('\n') + '\n';
const projection = new URL('./projection.tsv', import.meta.url);
if (mode === '--name-keys-only' && readFileSync(projection, 'utf8') !== output) {
  throw new Error('Pinned sources do not reproduce the current projection.tsv');
}
const nameKeys = projected.filter(([, item]) => item.nameKey).map(([id, { nameKey }]) => {
  if (!cleanName(english[nameKey])) throw new Error(`Missing English fallback for ${id}`);
  return [id, nameKey].join('\t');
});
if (!nameKeys.length) throw new Error('No item name keys found');
writeFileSync(new URL('./name-keys.tsv', import.meta.url), nameKeys.join('\n') + '\n');
console.log(`${nameKeys.length} direct name keys`);
if (mode === '--name-keys-only') process.exit(0);

writeFileSync(new URL('./blueprint-products.tsv', import.meta.url), blueprintProducts.sort().join('\n') + '\n');
writeFileSync(projection, output);
console.log(`${projected.length} identifiers, ${Buffer.byteLength(output)} UTF-8 bytes`);

const descriptions = [...entries]
  .filter(([, item]) => item.description)
  .sort(([a], [b]) => a < b ? -1 : a > b ? 1 : 0)
  .map(([id, item]) => `${id}\t${item.description}`);
writeFileSync(new URL('./descriptions.tsv', import.meta.url), descriptions.join('\n') + '\n');

// Use the pinned game IDs for resources whose paths are not under the classic item folders.
// Match the v2.1.1 inventory's explicit build-part exclusions even inside WFCD Resources.
const resourceIds = json(wfcdRoot, 'data/json/Resources.json')
  .filter(item => validId(item.uniqueName)
    && !/\/Resources\/Mechs\//i.test(item.uniqueName)
    && !/\b(blueprint|barrel|receiver|stock|blade|handle|hilt|chassis|systems|neuroptics|fuselage|engines|avionics|carapace|cerebrum|pod|wings|harness|link|disc|gauntlet|grip|ornament|rivet)\b/i.test(item.name))
  .map(item => item.uniqueName);
writeFileSync(new URL('../../../src/resourceIds.json', import.meta.url),
  JSON.stringify([...new Set(resourceIds)].sort(), null, 2) + '\n');

// Keep the names in English for the shared Incarnon family keys and Circuit rotation.
// Other inventory weapons still need a known ID so the tracker can confirm a family is missing.
const incarnonEntries = new Map();
const natives = new Set();
const inventoryWeaponSlots = new Set(['LongGuns', 'Pistols', 'Melee']);
for (const category of ['Primary', 'Secondary', 'Melee']) {
  for (const item of json(wfcdRoot, `data/json/${category}.json`)) {
    if (!validId(item.uniqueName)) continue;
    if (item.tags?.includes('Incarnon')) natives.add(item.uniqueName);
    incarnonEntries.set(item.uniqueName, [cleanName(item.name), category, '']);
  }
}
for (const [id, item] of Object.entries(json(pepRoot, 'ExportWeapons.json'))) {
  if (!validId(id)) continue;
  if (!inventoryWeaponSlots.has(item.productCategory)) {
    if (!natives.has(id)) incarnonEntries.delete(id);
    continue;
  }
  const [name, category] = incarnonEntries.get(id) ?? [];
  incarnonEntries.set(id, [cleanName(english[item.name] ?? name ?? item.name), item.productCategory ?? category ?? '', '']);
}
for (const [id, item] of Object.entries(json(pepRoot, 'ExportResources.json'))) {
  if (validId(id) && id.includes('/IncarnonAdapters/')) {
    incarnonEntries.set(id, [cleanName(english[item.name]), '', '']);
  }
}
for (const [id, item] of Object.entries(json(pepRoot, 'ExportRecipes.json'))) {
  if (validId(id) && natives.has(item.resultType)) incarnonEntries.set(id, ['', '', item.resultType]);
}
const incarnonRows = [...incarnonEntries]
  .filter(([, [name, , product]]) => name || product)
  .sort(([a], [b]) => a < b ? -1 : a > b ? 1 : 0)
  .map(([id, fields]) => [id, ...fields, natives.has(id) ? '1' : '0'].join('\t'));
writeFileSync(new URL('./mastery-incarnons.tsv', import.meta.url), incarnonRows.join('\n') + '\n');
console.log(`${incarnonRows.length} Incarnon lookup records`);
