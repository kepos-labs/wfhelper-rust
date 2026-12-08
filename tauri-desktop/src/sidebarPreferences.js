export const sidebarKey = 'wfhelper-sidebar-v1';
export const sidebarWidth = { rail: 60, min: 150, max: 480, defaultValue: 300 };
export const sidebarViews = ['Tableau de bord', 'Inventaire', 'Fonderie', 'Maîtrise', 'Statistiques',
  'Monde', 'Syndicats', 'Marché', 'Analyse des échanges', 'Reliques', 'Wiki', 'Rivens',
  'Analyse de partie', 'Missions', 'Réglages'];

export const canHideSidebarView = (view) => view !== 'Inventaire' && view !== 'Réglages';
const knownViews = new Set(sidebarViews);

function knownList(input) {
  return Array.isArray(input) ? [...new Set(input.filter(view => knownViews.has(view)))] : [];
}

export function normalizeSidebar(input) {
  const order = knownList(input?.order);
  for (const [index, view] of sidebarViews.entries()) {
    if (order.includes(view)) continue;
    const predecessor = sidebarViews[index - 1];
    order.splice(order.indexOf(predecessor) + 1, 0, view);
  }
  const labels = Object.fromEntries(sidebarViews.flatMap(view => {
    const value = input?.labels?.[view];
    if (typeof value !== 'string') return [];
    const label = [...value.replace(/\p{Cc}/gu, '').trim()].slice(0, 24).join('').trim();
    return label ? [[view, label]] : [];
  }));
  const width = Number.isFinite(input?.width)
    ? Math.min(sidebarWidth.max, Math.max(sidebarWidth.min, Math.round(input.width))) : sidebarWidth.defaultValue;
  return { order, hidden: knownList(input?.hidden).filter(canHideSidebarView), labels, width, compact: input?.compact === true };
}

export function readSidebar(storage) {
  try { return normalizeSidebar(JSON.parse(storage.getItem(sidebarKey))); }
  catch { return normalizeSidebar(null); }
}

export function moveSidebarView(preferences, view, offset) {
  const order = preferences.order.slice();
  const index = order.indexOf(view);
  const target = index + offset;
  if (index < 0 || ![-1, 1].includes(offset) || target < 0 || target >= order.length) return preferences;
  [order[index], order[target]] = [order[target], order[index]];
  return { ...preferences, order };
}

export function visibleSidebarViews(preferences, current) {
  return preferences.order.filter(view => view === current || !preferences.hidden.includes(view));
}

export function toggleSidebarCompact(preferences) {
  return { ...preferences, compact: !preferences.compact };
}

export function resizeSidebar(preferences, width) {
  if (!Number.isFinite(width)) return preferences;
  return width < sidebarWidth.min ? { ...preferences, compact: true }
    : normalizeSidebar({ ...preferences, width, compact: false });
}
