export const FISSURE_MODES = {
  all: 'Toutes les fissures standard',
  normal: 'Normales',
  steel: 'Route de l’Acier',
  railjack: 'Railjack',
};

export const FISSURE_MODE_KEY = 'wfhelper-rust:world-fissure-mode';

const sourceModes = new Map([
  ['Normale', 'normal'],
  ['Route de l’Acier', 'steel'],
  ['Tempête du Néant', 'railjack'],
  ['Tempête · Route de l’Acier', 'railjack'],
]);

const tiers = ['lith', 'meso', 'neo', 'axi', 'requiem', 'omnia'];

export function normalizeFissureMode(value) {
  return Object.hasOwn(FISSURE_MODES, value) ? value : 'normal';
}

export function readFissureMode() {
  try { return normalizeFissureMode(localStorage.getItem(FISSURE_MODE_KEY)); }
  catch { return 'normal'; }
}

function tierRank(tier) {
  const rank = tiers.indexOf(tier?.toLowerCase());
  return rank >= 0 ? rank : tiers.length;
}

export function filterFissures(rows, mode, era, now) {
  return rows.filter(row => {
    if (!Number.isFinite(row.end) || row.end <= now + 1500 || (era && era !== row.tier)) return false;
    const source = sourceModes.get(row.mode);
    return mode === 'all' ? source === 'normal' || source === 'steel' : source === mode;
  }).sort((first, second) => tierRank(first.tier) - tierRank(second.tier) || first.end - second.end);
}
