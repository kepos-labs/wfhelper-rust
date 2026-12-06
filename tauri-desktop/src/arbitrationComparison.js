import { eligibleArbitrationRun } from './arbitrationRunFilters.js';

function ratio(numerator, divisor) {
  return Number.isFinite(numerator) && divisor > 0 ? numerator / divisor : null;
}

const metrics = [
  ['Durée', 'duration', (run) => run.duration],
  ['Rotations', 'count', (run) => run.rotations],
  ['Drones', 'count', (run) => run.drones],
  ['Ennemis', 'count', (run) => run.enemies],
  ['Essence de Vitus', 'count', (run) => run.vitus],
  ['Drones par minute', 'rate', (run) => ratio(run.drones, run.duration / 60)],
  ['Ennemis par minute', 'rate', (run) => ratio(run.enemies, run.duration / 60)],
  ['Vitus par minute', 'rate', (run) => ratio(run.vitus, run.duration / 60)],
  ['Drones par rotation', 'rate', (run) => ratio(run.drones, run.rotations)],
  ['Ennemis par drone', 'rate', (run) => ratio(run.enemies, run.drones), 'min'],
];

export function arbitrationAveragePool(selected, filtered, history, scope) {
  const field = { missionType: 'type', node: 'label', squad: 'squad_size' }[scope];
  if (field) {
    const value = selected[0]?.[field];
    // The Rust projection uses "Arbitrage" when the node is absent.
    if (!value || (field === 'label' && (!value.trim() || value === 'Arbitrage'))) return [];
    return history.filter(run => eligibleArbitrationRun(run) && run[field] === value);
  }
  const candidates = scope === 'filtered' ? filtered : selected;
  return candidates.filter(eligibleArbitrationRun);
}

export function arbitrationComparison(runs, averagePool = runs) {
  const usablePool = averagePool.filter(eligibleArbitrationRun);
  return metrics.map(([label, format, measure, better = 'max']) => {
    const cells = runs.map((run) => {
      const value = measure(run);
      return { value: Number.isFinite(value) ? value : null, complete: eligibleArbitrationRun(run) };
    });
    const completeValues = cells.filter((cell) => cell.complete && cell.value !== null).map((cell) => cell.value);
    const best = completeValues.length >= 2 ? Math[better](...completeValues) : null;
    const averageValues = usablePool.map(measure).filter(Number.isFinite);
    return {
      label,
      format,
      mean: averageValues.length ? averageValues.reduce((sum, value) => sum + value, 0) / averageValues.length : null,
      cells: cells.map((cell) => ({
        value: cell.value,
        best: cell.complete && cell.value !== null && cell.value === best,
      })),
    };
  });
}
