export const WORLD_MODULES = {
  week: 'Cette semaine',
  cycles: 'Cycles planétaires',
  resets: 'Réinitialisations',
  vendors: 'Vendeurs',
  circuit: 'Circuit',
  fissures: 'Fissures',
  activities: 'Activités et invasions',
  nightwave: 'Boutique des Ondes nocturnes',
  baro: 'Baro Ki’Teer',
  bounties: 'Mises à prix',
};

const moduleIds = Object.keys(WORLD_MODULES);
export const DEFAULT_WORLD_LAYOUT = {
  order: moduleIds,
  hidden: [],
  wide: ['week', 'vendors', 'baro', 'bounties'],
};

function knownIds(value) {
  return Array.isArray(value) ? [...new Set(value.filter(id => moduleIds.includes(id)))] : [];
}

export function normalizeWorldLayout(value) {
  const hidden = knownIds(value?.hidden);
  return {
    order: [...new Set([...knownIds(value?.order), ...moduleIds])],
    hidden: hidden.length < moduleIds.length ? hidden : [],
    wide: Array.isArray(value?.wide) ? knownIds(value.wide) : DEFAULT_WORLD_LAYOUT.wide,
  };
}

export function updateWorldLayout(layout, id, action) {
  const index = layout.order.indexOf(id);
  if (index < 0) return layout;
  if (action === 'hide') {
    if (layout.hidden.includes(id)) return { ...layout, hidden: layout.hidden.filter(item => item !== id) };
    if (layout.hidden.length + 1 < layout.order.length) return { ...layout, hidden: [...layout.hidden, id] };
  }
  if (action === 'width') return {
    ...layout,
    wide: layout.wide.includes(id) ? layout.wide.filter(item => item !== id) : [...layout.wide, id],
  };
  const offset = action === 'up' ? -1 : action === 'down' ? 1 : 0;
  const target = index + offset;
  if (!offset || target < 0 || target >= layout.order.length) return layout;
  const order = layout.order.slice();
  [order[index], order[target]] = [order[target], order[index]];
  return { ...layout, order };
}
