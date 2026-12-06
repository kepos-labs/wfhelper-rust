import { profitTakerMetrics } from './profitTakerComparison.js';

export function profitTakerTrend(rows, enabled = profitTakerMetrics.map(([key]) => key)) {
  const keys = new Set(enabled);
  const runs = rows.filter(row => row.timings?.exclusion === null && Number.isFinite(row.date))
    .sort((a, b) => a.date - b.date || a.id.localeCompare(b.id));
  const min = runs[0]?.date;
  const max = runs.at(-1)?.date;
  let ceiling = 1;
  const series = profitTakerMetrics.filter(([key]) => keys.has(key)).map(([key, label]) => {
    const points = [];
    for (const run of runs) {
      const seconds = key === 'duration' ? run.duration : run.timings[key];
      if (!Number.isFinite(seconds) || seconds < 0) continue;
      ceiling = Math.max(ceiling, seconds);
      points.push({ id: run.id, date: run.date, seconds, x: max === min ? .5 : (run.date - min) / (max - min) });
    }
    return { key, label, points };
  });
  return { runs, series, min, max, ceiling };
}
