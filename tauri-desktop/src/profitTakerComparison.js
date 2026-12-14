export function profitTakerTime(seconds) {
  if (!Number.isFinite(seconds) || seconds < 0) return '—';
  const ms = Math.round(seconds * 1000);
  const minutes = Math.floor(ms / 60000);
  const remainder = String(Math.floor(ms / 1000) % 60).padStart(2, '0');
  return `${minutes}:${remainder}.${String(ms % 1000).padStart(3, '0')}`;
}

export const profitTakerMetrics = [
  ['duration', 'Total'], ['flight', 'Trajet'], ['shield', 'Boucliers'],
  ['leg', 'Pattes'], ['body', 'Corps'], ['pylon', 'Pylônes'],
];

function comparable(run) {
  return run?.timings?.exclusion === null && !run.duplicate
    && Number.isInteger(run.squad_size) && run.squad_size >= 1 && run.squad_size <= 4;
}

export function profitTakerBaselines(rows, run) {
  if (!comparable(run)) return [];
  return rows.filter(other => other.id !== run.id && comparable(other) && other.squad_size === run.squad_size);
}

function relativeDifference(current, reference) {
  return Number.isFinite(current) && Number.isFinite(reference) && reference > 0
    ? (current - reference) / reference : null;
}

export function profitTakerPhaseRows(timings) {
  let elapsed = Number.isFinite(timings?.flight) && timings.flight >= 0
    && timings.flight_unreliable !== true && timings.exclusion !== 'Trajet estimé'
    ? timings.flight : null;
  const phases = timings?.phases ?? [];
  return [1, 2, 3, 4].map(index => {
    const matches = phases.filter(phase => phase.index === index);
    const phase = matches.length === 1 ? matches[0] : null;
    elapsed = elapsed !== null && Number.isFinite(phase?.total) && phase.total >= 0
      ? elapsed + phase.total : null;
    return { index, phase, elapsed };
  });
}

export function profitTakerPersonalBest(rows, run) {
  if (!comparable(run) || !rows.some(candidate => candidate.id === run.id && comparable(candidate)
    && candidate.squad_size === run.squad_size)) return [];
  const others = profitTakerBaselines(rows, run);
  return profitTakerMetrics.flatMap(([key, label]) => {
    const measure = candidate => key === 'duration' ? candidate.duration : candidate.timings[key];
    const current = measure(run);
    if (!Number.isFinite(current) || current < 0) return [];
    let rank = 1;
    let poolSize = 1;
    let bestOther = Infinity;
    for (const other of others) {
      const value = measure(other);
      if (!Number.isFinite(value) || value < 0) continue;
      poolSize++;
      if (value < current) rank++;
      bestOther = Math.min(bestOther, value);
    }
    const change = relativeDifference(current, bestOther);
    return [{ label, current, rank, poolSize, reference: rank === 1 ? 'Partie suivante' : 'Meilleure partie', change }];
  });
}

export function profitTakerComparison(run, reference) {
  if (!reference || !profitTakerBaselines([reference], run).length) return [];
  const row = (label, current, previous) => ({
    label,
    current: current ?? null,
    previous: previous ?? null,
    difference: Number.isFinite(current) && Number.isFinite(previous) ? current - previous : null,
    relative: relativeDifference(current, previous),
  });
  const totals = profitTakerMetrics.map(([key, label]) => key === 'duration'
    ? row(label, run.duration, reference.duration)
    : row(label, run.timings[key], reference.timings[key]));
  const phases = [1, 2, 3, 4].map(phase => row(`Phase ${phase}`,
    run.timings.phases.find(value => value.index === phase)?.total,
    reference.timings.phases.find(value => value.index === phase)?.total));
  return [...totals, ...phases];
}
