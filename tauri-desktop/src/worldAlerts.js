export const MINUTES = [3, 5, 15, 30, 60];
export const MAX_CYCLE_MINUTES = 120;
export const CYCLE_NAMES = { earth: 'Terre', cetus: 'Cetus', vallis: 'Vallée Orbis', cambion: 'Puy de Cambion', duviri: 'Duviri' };
export const CYCLES = Object.values(CYCLE_NAMES);
export const TIERS = ['Lith', 'Meso', 'Neo', 'Axi', 'Requiem', 'Omnia'];
export const PLANETS = ['Ceres','Earth','Eris','Europa','Jupiter','Kuva Fortress','Lua','Mars','Mercury',
  'Neptune','Phobos','Pluto','Saturn','Sedna','Uranus','Venus','Void','Zariman','Deimos'];
export const MISSIONS = ['Alchemy','Assassination','Assault','Capture','Defection','Defense','Disruption',
  'Excavation','Exterminate','Hijack','Hive','Infested Salvage','Interception','Mobile Defense','Orphix',
  'Rescue','Sabotage','Skirmish','Spy','Survival','Void Armageddon','Void Cascade','Void Flood','Volatile'];
export const DIFFICULTIES = { any: 'Toutes', normal: 'Normale', steel: 'Route de l’Acier' };
export const MAX_RULES = 30;

const ruleFields = { tier: TIERS, mission: MISSIONS, mode: Object.keys(DIFFICULTIES), planet: PLANETS };
const normalized = value => String(value ?? '').trim().toLowerCase().replace(/\s+/gu, ' ');
const missionKey = value => {
  const key = normalized(value);
  return key === 'extermination' ? 'exterminate' : key;
};

function readRules(values) {
  const distinct = new Map();
  for (const value of Array.isArray(values) ? values.slice(0, MAX_RULES) : []) {
    if (!value || !Object.entries(ruleFields).every(([key, choices]) => value[key] === 'any' || choices.includes(value[key]))) continue;
    const rule = Object.fromEntries(Object.keys(ruleFields).map(key => [key, value[key]]));
    distinct.set(fissureRuleKey(rule), rule);
  }
  return [...distinct.values()];
}

export function fissureRuleKey(rule) {
  return JSON.stringify([rule.tier, rule.mission, rule.mode, rule.planet]);
}

export function readWorldAlerts(raw, now) {
  const values = raw?.settings;
  const minutes = MINUTES.includes(values?.minutes) ? values.minutes : 15;
  const cycleMinutes = values?.cycleMinutes;
  const selected = (value, choices) => choices.filter(choice => Array.isArray(value) && value.includes(choice));
  const seen = Object.fromEntries(Object.entries(raw?.seen ?? {}).filter(([id, end]) =>
    /^(baro|cycle|fissure|appearance):/.test(id) && id.length < 512 && Number.isSafeInteger(end) && end > now
  ).slice(0, 512));
  return {
    settings: {
      minutes,
      cycleMinutes: Number.isInteger(cycleMinutes) && cycleMinutes >= 0 && cycleMinutes <= MAX_CYCLE_MINUTES
        ? cycleMinutes : values ? minutes : 3,
      baro: values?.baro === true,
      baroArrival: values?.baroArrival === true,
      varziaRotation: values?.varziaRotation === true,
      cycles: selected(values?.cycles, CYCLES),
      tiers: selected(values?.tiers, TIERS),
      rules: readRules(values?.rules),
    },
    seen,
  };
}

export function alertsEnabled(settings) {
  return settings.baro || settings.baroArrival || settings.varziaRotation
    || settings.cycles.length > 0 || settings.tiers.length > 0 || (settings.rules?.length ?? 0) > 0;
}

function fissureIdentity(row) {
  return JSON.stringify(row.id ? [row.id, row.end] : [row.tier, row.mode, row.node, row.mission, row.end]);
}

function matchesFissure(rule, row) {
  const hard = row.mode === 'Route de l’Acier' || row.mode === 'Tempête · Route de l’Acier';
  const standard = row.mode === 'Normale' || row.mode === 'Tempête du Néant';
  return (rule.tier === 'any' || normalized(rule.tier) === normalized(row.tier))
    && (rule.mission === 'any' || missionKey(rule.mission) === missionKey(row.mission))
    && (rule.mode === 'any' || (rule.mode === 'steel' ? hard : standard))
    && (rule.planet === 'any' || normalized(row.node).includes('(' + normalized(rule.planet) + ')'));
}

export function newFissureAlerts(previous, current, settings, seen, now) {
  if (!settings.rules?.length || !Number.isSafeInteger(previous?.source)
    || !Number.isSafeInteger(current?.source) || previous.source >= current.source) return [];
  const prior = new Set((previous.fissures ?? []).map(fissureIdentity));
  const due = new Map();
  for (const row of current.fissures ?? []) {
    const identity = fissureIdentity(row);
    const id = 'appearance:' + identity;
    if (Number.isSafeInteger(row.end) && row.end > now && id.length < 512
      && !prior.has(identity) && !Object.hasOwn(seen, id) && settings.rules.some(rule => matchesFissure(rule, row))) {
      due.set(id, { id, nativeId: row.id, kind: 'appearance', end: row.end,
        label: 'Nouvelle fissure ' + row.tier + ' · ' + row.node + ' · ' + row.mode });
    }
  }
  return [...due.values()].sort((first, second) => first.end - second.end);
}

export function dueWorldAlerts(data, settings, seen, now) {
  const due = new Map();
  const add = (kind, identity, label, end, nativeId) => {
    const minutes = kind === 'cycle' ? settings.cycleMinutes ?? settings.minutes : settings.minutes;
    if (!Number.isSafeInteger(end) || end <= now || end > now + minutes * 60_000) return;
    const id = kind + ':' + JSON.stringify([...identity, end]);
    if (id.length < 512 && !Object.hasOwn(seen, id)) due.set(id, { id, kind, label, end, nativeId });
  };
  if (settings.baro && Number.isSafeInteger(data?.baro?.start) && data.baro.start <= now) {
    add('baro', [data.baro.start], 'Départ de Baro Ki’Teer', data.baro.end, 'departure');
  }
  for (const cycle of data?.cycles ?? []) {
    if (settings.cycles.includes(cycle.name)) add('cycle', [cycle.name], 'Fin du cycle · ' + cycle.name, cycle.end, cycle.name);
  }
  for (const fissure of data?.fissures ?? []) {
    if (settings.tiers.includes(fissure.tier)) {
      add('fissure', [fissure.tier, fissure.mode, fissure.node, fissure.mission],
        'Fin de la fissure ' + fissure.tier + ' · ' + fissure.node + ' · ' + fissure.mode, fissure.end, fissure.id);
    }
  }
  return [...due.values()].sort((a, b) => a.end - b.end);
}
