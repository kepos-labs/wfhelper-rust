import { isRankedGroup } from './inventoryRanks.js';
import { favoriteKey, marketFavorites, MARKET_FAVORITES_KEY } from './marketFavorites.js';

import { readView, saveView } from './viewPreferences.js';

const key = group => 'inventory:' + group;
const choice = value => ['yes', 'no'].includes(value) ? value : '';
const commonSorts = ['name', 'name-desc', 'quantity', 'quantity-asc'];
const priceSorts = ['category', 'platinum', 'platinum-asc', 'ducats', 'ducats-asc'];

export function groupPreferences(group, data = {}) {
  const values = data ?? {};
  const resources = group === 'resources';
  const completeOnly = group !== 'sets' || values.completeOnly !== false;
  const validSort = commonSorts.includes(values.sort) || (!resources && priceSorts.includes(values.sort))
    || (!completeOnly && values.sort === 'missing-parts');
  return {
    sort: validSort ? values.sort : 'name',
    completeOnly,
    category: typeof values.category === 'string' && values.category.length <= 120 ? values.category : '',
    copies: values.copies === true,
    mastered: resources ? '' : choice(values.mastered),
    vaulted: resources ? '' : choice(values.vaulted),
    favorite: resources ? '' : choice(values.favorite),
    minimum: !resources && Number.isFinite(values.minimum) && values.minimum > 0 ? values.minimum : undefined,
    rankFilter: isRankedGroup(group) || group === 'all' ? choice(values.rankFilter) : '',
    resourceMinimum: resources && typeof values.resourceMinimum === 'string' && /^\d{1,20}$/.test(values.resourceMinimum)
      ? values.resourceMinimum : '',
    valueScope: ['tradable', 'prime'].includes(values.valueScope)
      ? values.valueScope : isRankedGroup(group) ? 'tradable' : 'prime',
    valueFloor: [5, 10, 15].includes(values.valueFloor) ? values.valueFloor : 0,
  };
}

export function readGroup(group) {
  return groupPreferences(group, readView(key(group)));
}

export function saveGroup(group, values) {
  saveView(key(group), groupPreferences(group, values));
}

// A market favorite is the exact slug/rank/variant tuple. Never match localized names.
export function inventoryFavorite(row, estimate) {
  if (!estimate?.slug || row.build || (isRankedGroup(row.group) && estimate.max_rank != null && row.rank == null)) return null;
  let subtype = null;
  if (estimate.subtypes?.length) {
    const suffix = row.group === 'relics' ? row.id.match(/(Bronze|Silver|Gold|Platinum|Intact|Exceptional|Flawless|Radiant)$/)?.[1] : null;
    subtype = suffix
      ? ({ Bronze: 'intact', Silver: 'exceptional', Gold: 'flawless', Platinum: 'radiant' }[suffix] ?? suffix.toLowerCase())
      : row.category === 'Recipes' ? 'blueprint' : 'regular';
    if (!estimate.subtypes.includes(subtype)) return null;
  }
  return { slug: estimate.slug, name: row.originalName || row.name, rank: row.rank ?? null, subtype };
}

export function readFavorites() {
  const data = JSON.parse(localStorage.getItem(MARKET_FAVORITES_KEY) ?? '[]');
  if (!Array.isArray(data)) throw new Error('Favoris du Marché illisibles.');
  return marketFavorites(data);
}

export function toggleInventoryFavorite(item) {
  const current = readFavorites();
  const key = favoriteKey(item);
  const existing = current.find(entry => favoriteKey(entry) === key);
  if (existing?.alert) throw new Error('Supprime d’abord l’alerte associée dans Marché → Alertes.');
  const next = existing ? current.filter(entry => entry !== existing) : marketFavorites([...current, item]);
  if (!existing && next.length === current.length) throw new Error('Cet objet ne peut pas être ajouté aux favoris.');
  localStorage.setItem(MARKET_FAVORITES_KEY, JSON.stringify(next));
  return next;
}
