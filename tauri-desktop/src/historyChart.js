const DAY = 86_400_000;

export function projectHistoryChart(rows, resource, metric) {
  return projectHistorySeries(rows, row => row.resources.find(entry => entry.id === resource)?.[metric], metric === 'delta');
}

export function projectHistoryCounter(rows, field) {
  return projectHistorySeries(rows, row => row[field], true);
}

export function projectHistoryResources(rows, resource, showBalance, showChange) {
  const balances = showBalance ? projectHistoryChart(rows, resource, 'balance') : null;
  const changes = showChange ? projectHistoryChart(rows, resource, 'delta') : null;
  const source = changes ?? balances;
  if (!source) return null;

  const low = balances && balances.low < source.low ? balances.low : source.low;
  const high = balances && balances.high > source.high ? balances.high : source.high;
  const scale = value => chartY(value, low, high);
  const rescale = point => ({ ...point, y: scale(point.value) });
  return {
    ...source, low, high, zero: scale(0n),
    bars: changes?.points.map(rescale) ?? [],
    line: balances?.points.map(rescale) ?? [],
    paths: balances?.paths.map(path => path.map(rescale)) ?? [],
  };
}

function chartY(value, low, high) {
  return high === low ? 50 : 100 - Number((value - low) * 10_000n / (high - low)) / 100;
}

export function summarizeHistoryCounter(rows, field) {
  let total = 0n;
  let known = 0;
  for (const row of rows) {
    if (row[field] == null) continue;
    total += BigInt(row[field]);
    known++;
  }
  return { total: known ? total : null, known };
}

export function fillTradeChartMonths(flows, start, end) {
  if (!flows.length) return [];
  const monthIndex = period => Number(period.slice(0, 4)) * 12 + Number(period.slice(5, 7)) - 1;
  const first = monthIndex(start || flows.at(-1).period);
  const last = monthIndex(end || flows[0].period);
  if (last < first || last - first > 240) return flows;

  const observed = new Map(flows.map(flow => [flow.period, flow]));
  return Array.from({ length: last - first + 1 }, (_, offset) => {
    const index = first + offset;
    const period = String(Math.floor(index / 12)).padStart(4, '0') + '-'
      + String(index % 12 + 1).padStart(2, '0');
    return observed.get(period) ?? { period, received: 0n, spent: 0n, balance: 0n };
  });
}

function projectHistorySeries(rows, readValue, zeroBaseline) {
  const series = rows.map(row => {
    const reading = readValue(row);
    return {
      date: row.date,
      day: Date.parse(row.date + 'T00:00:00Z') / DAY,
      value: reading == null ? null : BigInt(reading),
    };
  }).sort((a, b) => a.day - b.day);
  const known = series.filter(point => point.value !== null);
  if (!known.length) return null;

  let low = zeroBaseline ? 0n : known[0].value;
  let high = low;
  for (const { value } of known) {
    if (value < low) low = value;
    if (value > high) high = value;
  }
  const span = series.at(-1).day - series[0].day;
  const y = value => chartY(value, low, high);
  const points = [];
  const paths = [];
  let current = null;
  let previousDay = null;
  for (const sample of series) {
    if (sample.value === null) {
      current = null;
      continue;
    }
    const point = {
      ...sample,
      x: span === 0 ? 50 : 100 * (sample.day - series[0].day) / span,
      y: y(sample.value),
    };
    points.push(point);
    if (current === null || sample.day !== previousDay + 1) {
      current = [];
      paths.push(current);
    }
    current.push(point);
    previousDay = sample.day;
  }
  return { low, high, points, paths, zero: y(0n), span,
    start: series[0].date, end: series.at(-1).date };
}
