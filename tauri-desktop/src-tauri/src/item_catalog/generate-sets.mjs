// Usage: node generate-sets.mjs <unpacked WFCD 1.1276.6 root> <unpacked PEP 0.6.8 root>
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { FULL_SET_OVERRIDES } from '../../../../src/lib/inventory/fullSetOverrides.ts';
import { mergeDuplicateIngredients } from '../../../../config/shared/recipeRows.ts';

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
const roots = new Map();
const sets = new Map();
const masterySets = new Map();
const directMasteryTrades = new Map();
for (const category of categories) {
  for (const root of json(`data/json/${category}.json`)) {
    if (!root.uniqueName?.startsWith('/Lotus/')) continue;
    roots.set(root.uniqueName, category);
    if (root.tradable === true && !root.components?.length) {
      directMasteryTrades.set(root.uniqueName, category);
    }
    if (!Array.isArray(root.components)) continue;
    const parts = new Map();
    for (const part of root.components) {
      const path = part.uniqueName;
      if (!path?.includes('/Types/Recipes/') || /\/(MiscItems|Research)\//i.test(path)) continue;
      const aliases = [...new Set([path, path.replace(/Blueprint$/, 'Component'),
        path.replace(/Component$/, 'Blueprint'), `${path}Blueprint`])];
      const tradeable = aliases.filter((id) => components.get(id)?.tradable === true);
      if (!root.isPrime && tradeable.length !== 1) continue;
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
      const target = root.isPrime ? sets : masterySets;
      target.set(root.uniqueName, [root.uniqueName, category, [...parts]]);
    }
  }
}

const overrideGroups = {
  mantis_set: 'Landing Craft', scimitar_set: 'Landing Craft', xiphos_set: 'Landing Craft', parallax_set: 'Landing Craft',
  bonewidow_set: 'Necramechs', voidrig_set: 'Necramechs', damaged_necramech_set: 'Necramechs',
  damaged_necramech_weapon_set: 'Arch-Gun', kavasa_prime_kubrow_collar_set: 'Companions',
  prisma_shade_set: 'Sentinels',
};
const syntheticNames = {
  damaged_necramech_set: 'Nécramech endommagé',
  damaged_necramech_weapon_set: 'Arme de Nécramech endommagée',
};
for (const override of FULL_SET_OVERRIDES) {
  const { rootUniqueName, slug } = override;
  const category = roots.get(rootUniqueName) ?? overrideGroups[slug];
  if (!category) throw new Error(`Unknown override category: ${slug}`);
  const parts = new Map();
  for (const part of override.components) {
    const required = part.itemCount ?? 1;
    if (!part.uniqueName.startsWith('/Lotus/') || !Number.isSafeInteger(required) || required < 1) {
      throw new Error(`Invalid override part: ${slug}`);
    }
    parts.set(part.uniqueName, (parts.get(part.uniqueName) ?? 0) + required);
  }
  const entry = [rootUniqueName, category, [...parts]];
  if (syntheticNames[slug]) entry.push(syntheticNames[slug]);
  masterySets.set(rootUniqueName, entry);
}

for (const [file, entries] of [['prime-sets.json', sets], ['mastery-sets.json', masterySets]]) {
  const data = '[\n' + [...entries.keys()].sort().map((id) => JSON.stringify(entries.get(id))).join(',\n') + '\n]\n';
  writeFileSync(new URL(file, import.meta.url), data);
  console.log(`${file}: ${entries.size} sets, ${Buffer.byteLength(data)} UTF-8 bytes`);
}
const direct = [...directMasteryTrades.keys()].sort().filter(id => !sets.has(id) && !masterySets.has(id))
  .map(id => [id, directMasteryTrades.get(id)]);
const directData = direct.map(row => row.join('\t')).join('\n') + '\n';
writeFileSync(new URL('./mastery-direct-trades.tsv', import.meta.url), directData);
console.log(`mastery-direct-trades.tsv: ${direct.length} weapons and companions`);

const purchasable = Object.entries(recipes).filter(([id, recipe]) =>
  id.startsWith('/Lotus/') && roots.has(recipe.resultType) && Array.isArray(recipe.ingredients)
  && (recipe.excludeFromMarket === false
    || (recipe.excludeFromMarket == null && Number.isSafeInteger(recipe.creditsCost))));
const marketBlueprintData = purchasable
  .sort(([a], [b]) => a < b ? -1 : a > b ? 1 : 0)
  .map(([id, recipe]) => [id, recipe.resultType,
    Number.isSafeInteger(recipe.creditsCost) && recipe.creditsCost >= 0 ? recipe.creditsCost : '-'].join('\t'))
  .join('\n') + '\n';
writeFileSync(new URL('./mastery-market-blueprints.tsv', import.meta.url), marketBlueprintData);
console.log(`mastery-market-blueprints.tsv: ${purchasable.length} exact blueprints`);

const masterable = new Set(readFileSync(new URL('../wfcd-masterable-1.1276.6.txt', import.meta.url), 'utf8')
  .split(/\r?\n/u));
const dojoByItem = new Map();
const dojoBlueprints = new Map();
for (const [blueprint, research] of Object.entries(pepJson('ExportDojoRecipes.json').research)) {
  const id = recipes[blueprint]?.resultType;
  if (!masterable.has(id)) continue;
  const blueprints = dojoBlueprints.get(id) ?? [];
  blueprints.push(blueprint);
  dojoBlueprints.set(id, blueprints);
  const price = research.replicatePrice;
  const previous = dojoByItem.get(id);
  if (Number.isSafeInteger(price) && price >= 0) dojoByItem.set(id, typeof previous === 'number' ? Math.min(previous, price) : price);
  else if (!dojoByItem.has(id)) dojoByItem.set(id, '-');
}
const dojoRows = [...dojoByItem.keys()].sort().map(id =>
  [id, dojoByItem.get(id), ...dojoBlueprints.get(id).sort()].join('\t')).join('\n') + '\n';
writeFileSync(new URL('./mastery-dojo-research.tsv', import.meta.url), dojoRows);
console.log(`mastery-dojo-research.tsv: ${dojoByItem.size} equipment records`);

const offeredProducts = new Set([...purchasable.map(([, recipe]) => recipe.resultType), ...dojoByItem.keys()]);
const listedBlueprints = new Set([...purchasable.map(([id]) => id), ...[...dojoBlueprints.values()].flat()]);
const otherBlueprints = Object.entries(recipes)
  .filter(([id, recipe]) => offeredProducts.has(recipe.resultType) && !listedBlueprints.has(id)
    && Array.isArray(recipe.ingredients))
  .map(([id, recipe]) => [id, recipe.resultType].join('\t'))
  .sort();
writeFileSync(new URL('./mastery-other-blueprints.tsv', import.meta.url), otherBlueprints.map(row => row + '\n').join(''));
console.log(`mastery-other-blueprints.tsv: ${otherBlueprints.length} additional ownership links`);
const masteryEquipment = new Map();
const masteryCategories = new Map();
const masteryParts = new Map();
const masteryCardParts = new Map();
const unshippedComponentCatalogues = new Set([
  'Components.json', 'Enemy.json', 'Glyphs.json', 'Node.json', 'Quests.json',
  'Railjack.json', 'SentinelWeapons.json', 'Sigils.json', 'Skins.json',
]);
const componentCatalogue = new Map(components);
for (const file of readdirSync(join(root, 'data/json')).sort()) {
  if (!file.endsWith('.json') || unshippedComponentCatalogues.has(file)) continue;
  for (const entry of json(`data/json/${file}`)) componentCatalogue.set(entry.uniqueName, entry);
}
const blueprintsByProduct = new Map();
for (const [blueprint, recipe] of Object.entries(recipes)) {
  if (!recipe.resultType) continue;
  const links = blueprintsByProduct.get(recipe.resultType) ?? [];
  links.push([blueprint, recipe.consumeOnUse === false]);
  blueprintsByProduct.set(recipe.resultType, links);
}
function cardPart(rootId, part) {
  const id = part.uniqueName;
  const product = recipes[id]?.resultType;
  const builtId = product && product !== rootId ? product : id;
  // Raw resources use the actual material pile even if a reusable recipe can make more.
  const leaf = /\/(MiscItems|Research)\//i.test(id);
  const links = leaf ? [] : product ? [[id, recipes[id].consumeOnUse === false]]
    : blueprintsByProduct.get(id) ?? [];
  const metadata = part.name || part.imageName || part.drops ? part : componentCatalogue.get(id) ?? part;
  return [id, part.itemCount, metadata.tradable === true, builtId === id ? null : builtId, links];
}
const modularCardComponent = /\/(?:HoverboardParts\/PartComponents\/.*Deck$|OperatorAmplifiers\/.*\/Barrel\/|SUModularSecondarySet1\/Barrel\/|InfKitGun\/Barrels\/)/;
const recipeProducts = new Set(Object.values(recipes).map(recipe => recipe.resultType));
const equipmentLevelCaps = new Map();
const masteryProductCategories = new Map();
for (const name of ['Weapons', 'Warframes', 'Sentinels', 'RailjackWeapons']) {
  for (const [id, row] of Object.entries(pepJson(`Export${name}.json`))) {
    // Electron uses productCategory for these families, which WFCD groups
    // with Warframes and Primary weapons respectively.
    if (row.productCategory === 'MechSuits') masteryProductCategories.set(id, 'Nécramechs');
    if (row.productCategory === 'OperatorAmps') masteryProductCategories.set(id, 'Amplificateurs');
    equipmentLevelCaps.set(id, Number.isSafeInteger(row.maxLevelCap) && row.maxLevelCap > 30 ? row.maxLevelCap : 30);
  }
}
const suitCategories = new Set(['Warframes', 'Archwing', 'Sentinels', 'Pets']);
const weaponCategories = new Set(['Primary', 'Secondary', 'Melee', 'Arch-Gun', 'Arch-Melee', 'SentinelWeapons']);
for (const category of [...categories, 'Pets', 'Railjack', 'Misc', 'Gear']) {
  for (const item of json(`data/json/${category}.json`)) {
    const id = item.uniqueName;
    const hasCardComponents = (masterable.has(id) || category === 'Misc' && modularCardComponent.test(id))
      && category !== 'SentinelWeapons' && Array.isArray(item.components);
    if (hasCardComponents && !masteryCardParts.has(id)) {
      const source = item.components.filter(part => part.uniqueName?.startsWith('/Lotus/'));
      const merged = mergeDuplicateIngredients(source, part => part.itemCount,
        (part, itemCount) => ({ ...part, itemCount }));
      if (merged.length) masteryCardParts.set(id, merged.slice(0, 8).map(part => cardPart(id, part)));
    }
    if (!masterable.has(id) && !sets.has(id) && !masterySets.has(id)) continue;
    const display = masteryProductCategories.get(id) ?? {
      Warframes: 'Warframes', Primary: 'Principales', Secondary: 'Secondaires', Melee: 'Mêlée',
      Sentinels: 'Compagnons', SentinelWeapons: 'Compagnons', Pets: 'Compagnons',
      Archwing: 'Archwing', 'Arch-Gun': 'Archwing', 'Arch-Melee': 'Archwing',
    }[category];
    if (display && !masteryCategories.has(id)) masteryCategories.set(id, display);
    if (masterable.has(id) && !sets.has(id) && !masterySets.has(id) && Array.isArray(item.components)) {
      const parts = new Map();
      for (const part of item.components) {
        const key = part.uniqueName;
        if (!key?.startsWith('/Lotus/') || key === id || /\/(MiscItems|Research)\//i.test(key)) continue;
        const product = recipes[key]?.resultType ?? key;
        // A parent blueprint is not a finished piece of its own product.
        if (product === id || !(masterable.has(product) || recipeProducts.has(product) || components.has(product))) continue;
        if (/Blueprint$/i.test(product)) continue;
        if (!Number.isSafeInteger(part.itemCount) || part.itemCount < 1) continue;
        parts.set(product, Math.max(parts.get(product) ?? 0, part.itemCount));
      }
      if (parts.size) masteryParts.set(id, [...parts]);
    }
    if (typeof item.isPrime !== 'boolean') continue;
    const vault = typeof item.vaulted === 'boolean' ? Number(item.vaulted) : '-';
    const rank = Number.isSafeInteger(item.masteryReq) && item.masteryReq >= 0 ? item.masteryReq : '-';
    const cap = equipmentLevelCaps.get(id) ?? '-';
    const xpPerRank = suitCategories.has(category) ? 200 : weaponCategories.has(category) ? 100 : '-';
    const previous = masteryEquipment.get(id);
    masteryEquipment.set(id, [Number(item.isPrime),
      previous && vault === '-' ? previous[1] : vault,
      previous && rank === '-' ? previous[2] : rank,
      cap, previous && xpPerRank === '-' ? previous[4] : xpPerRank]);
  }
}
const masteryStatus = [...masteryEquipment.keys()].sort().map(id => [id, ...masteryEquipment.get(id)].join('\t')).join('\n') + '\n';
writeFileSync(new URL('./mastery-equipment-status.tsv', import.meta.url), masteryStatus);
console.log(`mastery-equipment-status.tsv: ${masteryEquipment.size} exact equipment records`);
writeFileSync(new URL('./mastery-categories.tsv', import.meta.url),
  [...masteryCategories.keys()].sort().map(id => `${id}\t${masteryCategories.get(id)}`).join('\n') + '\n');

const masteryPartRows = [...masteryParts.keys()].sort().map(id => JSON.stringify([id, masteryParts.get(id)]));
writeFileSync(new URL('./mastery-component-counts.json', import.meta.url), '[\n' + masteryPartRows.join(',\n') + '\n]\n');
console.log(`mastery-component-counts.json: ${masteryPartRows.length} additional equipment records`);

const cardRows = [...masteryCardParts.keys()].sort().map(id => JSON.stringify([id, masteryCardParts.get(id)]));
writeFileSync(new URL('./mastery-card-components.json', import.meta.url), '[\n' + cardRows.join(',\n') + '\n]\n');
console.log(`mastery-card-components.json: ${cardRows.length} equipment records`);
