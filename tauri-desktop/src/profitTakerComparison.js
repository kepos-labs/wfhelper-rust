export const profitTakerMetrics = [
  ['duration', 'Total'], ['flight', 'Trajet'], ['shield', 'Boucliers'],
  ['leg', 'Pattes'], ['body', 'Corps'], ['pylon', 'Pylônes'],
];

export function profitTakerBaselines(rows, run) {
  if (run.timings?.exclusion !== null) return [];
  return rows.filter(other => other.id !== run.id && other.timings?.exclusion === null
    && (other.squad_size ?? null) === (run.squad_size ?? null));
}

export function profitTakerComparison(run, reference) {
  if (!reference || !profitTakerBaselines([reference], run).length) return [];
  const row = (label, current, previous) => ({
    label,
    current: current ?? null,
    previous: previous ?? null,
    difference: Number.isFinite(current) && Number.isFinite(previous) ? current - previous : null,
  });
  const totals = profitTakerMetrics.map(([key, label]) => key === 'duration'
    ? row(label, run.duration, reference.duration)
    : row(label, run.timings[key], reference.timings[key]));
  const phases = [1, 2, 3, 4].map(phase => row(`Phase ${phase}`,
    run.timings.phases.find(value => value.index === phase)?.total,
    reference.timings.phases.find(value => value.index === phase)?.total));
  return [...totals, ...phases];
}
