export const MINUTES = [5, 15, 30, 60];
export const CYCLES = ['Terre', 'Cetus', 'Vallée Orbis', 'Puy de Cambion', 'Duviri'];
export const TIERS = ['Lith', 'Meso', 'Neo', 'Axi', 'Requiem', 'Omnia'];

export function readWorldAlerts(raw, now) {
  const values = raw?.settings;
  const selected = (value, choices) => choices.filter(choice => Array.isArray(value) && value.includes(choice));
  const seen = Object.fromEntries(Object.entries(raw?.seen ?? {}).filter(([id, end]) =>
    /^(baro|cycle|fissure):/.test(id) && id.length < 512 && Number.isSafeInteger(end) && end > now
  ).slice(0, 512));
  return {
    settings: {
      minutes: MINUTES.includes(values?.minutes) ? values.minutes : 15,
      baro: values?.baro === true,
      cycles: selected(values?.cycles, CYCLES),
      tiers: selected(values?.tiers, TIERS),
    },
    seen,
  };
}

export function alertsEnabled(settings) {
  return settings.baro || settings.cycles.length > 0 || settings.tiers.length > 0;
}

export function dueWorldAlerts(data, settings, seen, now) {
  const due = new Map();
  const add = (kind, identity, label, end) => {
    if (!Number.isSafeInteger(end) || end <= now || end > now + settings.minutes * 60_000) return;
    const id = kind + ':' + JSON.stringify([...identity, end]);
    if (id.length < 512 && !Object.hasOwn(seen, id)) due.set(id, { id, kind, label, end });
  };
  if (settings.baro && Number.isSafeInteger(data?.baro?.start) && data.baro.start <= now) {
    add('baro', [data.baro.start], 'Départ de Baro Ki’Teer', data.baro.end);
  }
  for (const cycle of data?.cycles ?? []) {
    if (settings.cycles.includes(cycle.name)) add('cycle', [cycle.name], 'Fin du cycle · ' + cycle.name, cycle.end);
  }
  for (const fissure of data?.fissures ?? []) {
    if (settings.tiers.includes(fissure.tier)) {
      add('fissure', [fissure.tier, fissure.mode, fissure.node, fissure.mission],
        'Fin de la fissure ' + fissure.tier + ' · ' + fissure.node + ' · ' + fissure.mode, fissure.end);
    }
  }
  return [...due.values()].sort((a, b) => a.end - b.end);
}