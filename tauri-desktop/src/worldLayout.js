export const WORLD_MODULES = {
  week: 'Cette semaine',
  cycles: 'Cycles planétaires',
  resets: 'Réinitialisations',
  vendors: 'Vendeurs',
  resurgence: 'Résurgence Prime',
  circuit: 'Circuit',
  fissures: 'Fissures',
  activities: 'Activités',
  invasions: 'Invasions',
  nightwave: 'Boutique des Ondes nocturnes',
  baro: 'Baro Ki’Teer',
  bounties: 'Mises à prix',
};

const moduleIds = Object.keys(WORLD_MODULES);
export const DEFAULT_WORLD_LAYOUT = {
  order: moduleIds,
  hidden: [],
  wide: ['week', 'vendors', 'baro', 'bounties'],
  columns: {},
};
const MAX_WORLD_PRESETS = 24;
export const MAX_WORLD_PRESET_NAME = 60;

function knownIds(value) {
  return Array.isArray(value) ? [...new Set(value.filter(id => moduleIds.includes(id)))] : [];
}

export function normalizeWorldLayout(value) {
  const oldLayout = Array.isArray(value?.order) && value.order.includes('activities') && !value.order.includes('invasions');
  const order = oldLayout ? value.order.flatMap(id => id === 'activities' ? [id, 'invasions'] : [id]) : value?.order;
  const hidden = knownIds(value?.hidden);
  if (oldLayout && hidden.includes('activities') && !hidden.includes('invasions')) hidden.push('invasions');
  const wide = Array.isArray(value?.wide) ? knownIds(value.wide) : DEFAULT_WORLD_LAYOUT.wide;
  const columns = Object.fromEntries(moduleIds.flatMap(id => {
    const column = value?.columns?.[id];
    return !wide.includes(id) && (column === 1 || column === 2) ? [[id, column]] : [];
  }));
  return {
    order: [...new Set([...knownIds(order), ...moduleIds])],
    hidden: hidden.length < moduleIds.length ? hidden : [],
    wide,
    columns,
  };
}

export function normalizeWorldLayouts(value) {
  const legacy = Array.isArray(value?.order) ? value : null;
  return {
    narrow: normalizeWorldLayout(legacy ?? value?.narrow),
    wide: normalizeWorldLayout(legacy ?? value?.wide),
  };
}

// Project the World part of WFHelper's presets onto the Rust panels.
export const WORLD_LAYOUT_PRESETS = [
  ['compactTrader', 'Échanges', ['fissures', 'cycles', 'vendors', 'activities', 'baro'], ['resets', 'circuit', 'bounties']],
  ['dailyChecklist', 'Suivi quotidien', ['resets', 'cycles', 'fissures', 'activities', 'vendors', 'bounties', 'baro'], ['circuit']],
  ['relicFarmer', 'Collecte de reliques', ['fissures', 'cycles', 'vendors', 'circuit', 'bounties', 'baro'], ['activities', 'resets']],
  ['masteryFocus', 'Maîtrise', ['circuit', 'vendors', 'cycles', 'fissures', 'resets', 'baro'], ['activities', 'bounties']],
  ['runAnalyst', 'Analyse de partie', ['cycles', 'resets', 'fissures', 'activities'], ['vendors', 'circuit', 'baro', 'bounties']],
].map(([id, name, order, hidden]) => ({
  id, name, layout: normalizeWorldLayout({ order, hidden }),
}));

const presetNameKey = name => name.trim().normalize('NFC').toLowerCase();

export function normalizeWorldPresets(value) {
  const presets = new Map();
  for (const preset of Array.isArray(value) ? value.slice(0, MAX_WORLD_PRESETS) : []) {
    const name = typeof preset?.name === 'string' ? preset.name.trim() : '';
    if (!name || name.length > MAX_WORLD_PRESET_NAME
      || ![preset.layout, preset.layout?.narrow, preset.layout?.wide].some(layout => Array.isArray(layout?.order))) continue;
    const key = presetNameKey(name);
    if (!presets.has(key)) presets.set(key, { name, layout: normalizeWorldLayouts(preset.layout) });
  }
  return [...presets.values()];
}

export function saveWorldPreset(presets, name, layout, overwrite = false) {
  name = name.trim();
  if (!name || name.length > MAX_WORLD_PRESET_NAME) return null;
  const key = presetNameKey(name);
  const index = presets.findIndex(preset => presetNameKey(preset.name) === key);
  if (index >= 0 ? !overwrite : presets.length >= MAX_WORLD_PRESETS) return null;
  const next = presets.slice();
  const entry = { name, layout: normalizeWorldLayouts(layout) };
  if (index < 0) next.push(entry);
  else next[index] = entry;
  return next;
}

export function updateWorldLayout(layout, id, action) {
  const index = layout.order.indexOf(id);
  if (index < 0) return layout;
  if (action === 'hide') {
    if (layout.hidden.includes(id)) return { ...layout, hidden: layout.hidden.filter(item => item !== id) };
    if (layout.hidden.length + 1 < layout.order.length) return { ...layout, hidden: [...layout.hidden, id] };
  }
  if (['width', 'left', 'right', 'auto'].includes(action)) {
    const columns = { ...layout.columns };
    delete columns[id];
    if (action === 'left' || action === 'right') columns[id] = action === 'left' ? 1 : 2;
    const wide = layout.wide.filter(item => item !== id);
    if (action === 'width' && !layout.wide.includes(id)) wide.push(id);
    return { ...layout, columns, wide };
  }
  const offset = action === 'up' ? -1 : action === 'down' ? 1 : 0;
  const target = index + offset;
  if (!offset || target < 0 || target >= layout.order.length) return layout;
  const order = layout.order.slice();
  [order[index], order[target]] = [order[target], order[index]];
  return { ...layout, order };
}
