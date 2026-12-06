export const WORLD_DETACHED_PANELS = {
  overview: { name: 'Monde', tab: 'Vue d’ensemble', full: true },
  cycles: { name: 'Cycles planétaires', tab: 'Cycles' },
  fissures: { name: 'Fissures', tab: 'Fissures' },
  'fissure-alerts': { name: 'Réglages des alertes de rotation' },
  activities: { name: 'Activités', tab: 'Activités' },
  invasions: { name: 'Invasions', tab: 'Invasions' },
  baro: { name: 'Baro Ki’Teer', tab: 'Baro' },
  tracker: { name: 'Quotidien / Hebdo', tab: 'Quotidien / Hebdo' },
  arbitrations: { name: 'Arbitrages', tab: 'Arbitrages' },
};

export function detachedWorldPanel(search, label) {
  const panels = new URLSearchParams(search).getAll('world-panel');
  if (panels.length !== 1 || label !== 'world-' + panels[0]) return null;
  const [id] = panels;
  return Object.hasOwn(WORLD_DETACHED_PANELS, id) ? { id, ...WORLD_DETACHED_PANELS[id] } : null;
}
