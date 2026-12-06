import { normalizeSidebar, sidebarWidth } from './sidebarPreferences.js';

export const sidebarTransferLimit = 64 * 1024;
const ownKind = 'wfhelper-sidebar';
const legacyNames = new Map([
  ['dashboard', 'Tableau de bord'], ['inventory', 'Inventaire'], ['foundry', 'Fonderie'],
  ['mastery', 'Maîtrise'], ['stats', 'Statistiques'], ['world', 'Monde'], ['syndicates', 'Syndicats'],
  ['market', 'Marché'], ['analytics', 'Analyse des échanges'], ['relics', 'Reliques'],
  ['wiki', 'Wiki'], ['rivens', 'Rivens'], ['arbi', 'Analyse de partie'], ['missions', 'Missions'],
  ['settings', 'Réglages'],
]);

export function exportSidebar(preferences) {
  return JSON.stringify({ kind: ownKind, version: 1, preferences: normalizeSidebar(preferences) }, null, 2);
}

export function parseSidebarTransfer(text) {
  if (new TextEncoder().encode(text).length > sidebarTransferLimit) throw new Error('size');
  const parsed = JSON.parse(text.replace(/^\uFEFF/, ''));
  const legacy = parsed?.kind === 'wfhelper-customization';
  const entry = legacy ? parsed.workspace?.sidebar : parsed?.preferences;
  if (parsed?.version !== 1 || (!legacy && parsed.kind !== ownKind)
    || !Array.isArray(entry?.order) || !Array.isArray(entry.hidden)) throw new Error('format');
  if (!legacy) return { source: 'WFHelper Rust', preferences: normalizeSidebar(entry) };
  const order = entry.order.map(id => legacyNames.get(id)).filter(Boolean);
  if (!order.length) throw new Error('format');
  return {
    source: 'WFHelper',
    preferences: normalizeSidebar({
      order, hidden: entry.hidden.map(id => legacyNames.get(id)),
      labels: Object.fromEntries([...legacyNames].map(([id, name]) => [name, entry.labels?.[id]])),
      width: entry.width < sidebarWidth.min ? sidebarWidth.defaultValue : entry.width,
      compact: Number.isFinite(entry.width) && entry.width < sidebarWidth.min,
    }),
  };
}
