const pairByKind = {
  earth: ['day', 'night'],
  cetus: ['day', 'night'],
  vallis: ['warm', 'cold'],
  cambion: ['fass', 'vome'],
};

const labels = new Map(Object.entries({
  day: 'Jour', night: 'Nuit', warm: 'Chaud', cold: 'Froid', fass: 'Fass', vome: 'Vome',
  anger: 'Colère', joy: 'Joie', envy: 'Envie', sorrow: 'Tristesse', fear: 'Peur',
}));

function phaseLabel(phase) {
  return phase ? labels.get(phase.toLowerCase()) ?? phase : null;
}

export function cycleDisplay(cycle, now) {
  const left = cycle.end - now;
  if (!Number.isFinite(left) || left <= 0) return null;
  const phase = cycle.phase?.toLowerCase();
  const pair = pairByKind[cycle.kind];
  const next = cycle.kind === 'duviri' ? cycle.nextPhase
    : pair?.includes(phase) ? pair.find(value => value !== phase) : null;
  const seconds = Math.ceil(left / 1000);
  const time = [Math.floor(seconds / 3600) ? Math.floor(seconds / 3600) + ' h' : '',
    Math.floor(seconds / 60) ? Math.floor(seconds / 60) % 60 + ' min' : '', seconds % 60 + ' s']
    .filter(Boolean).join(' ');
  const duration = cycle.end - cycle.start;
  return { phase: phaseLabel(cycle.phase), next: phaseLabel(next), time,
    urgent: Boolean(pair && duration > 0 && left / duration < 0.2) };
}
