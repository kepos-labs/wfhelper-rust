const DAY = 86_400_000;

// Keep the calendar visible when a series is hidden. No fabricated samples:
// the empty axis has neither bars nor keyboard/tooltip targets.
export function visibleChart(rows, resourceId, counterId, showBalance, showChange, expanded, before) {
  const series = counterId ? projectHistoryCounter(rows, counterId) : null;
  const full = counterId
    ? series && { ...series, bars: series.points, line: [] }
    : projectHistoryResources(rows, resourceId, true, true, before);
  const empty = !full || (full.high === 0n && full.low === 0n);
  if (!expanded && empty) return null;
  if (full && !empty) {
    // A flat balance still has observations, but only the first reading and
    // dates with a change need dots, even if the change bars are hidden.
    const changed = new Set(full.bars.filter(point => point.value !== 0n).map(point => point.date));
    const markers = full.line.filter((point, index) => !index || changed.has(point.date));
    if (showChange && (counterId || showBalance)) return { ...full, markers };
    if (!counterId && (showBalance || showChange)) {
      const visible = projectHistoryResources(rows, resourceId, showBalance, showChange, before);
      if (visible) return { ...visible, markers: showBalance ? markers : [] };
    }
  }
  if (!rows.length) return null;
  let start = rows[0].date;
  let end = start;
  for (const { date } of rows) {
    if (date < start) start = date;
    if (date > end) end = date;
  }
  return { low: 0n, high: 0n, start, end, span: (Date.parse(end) - Date.parse(start)) / DAY, bars: [], line: [], markers: [] };
}

// Electron's 1/2/5 tick spacing, keeping the bounds exact for imported u64 values.
export function chartScale(model, expanded) {
  const low = model.low < 0n ? model.low : 0n;
  const high = model.high > 0n ? model.high : 0n;
  const target = expanded ? 8n : 5n;
  const span = high - low;
  let base = 1n;
  while (base * 10n * target < span) base *= 10n;
  const step = [base, 2n * base, 5n * base, 10n * base].find(value => value * target >= span);
  const start = (low - step + 1n) / step * step;
  const end = span === 0n ? step : (high + step - 1n) / step * step;
  const ticks = [];
  for (let tick = end; tick >= start; tick -= step) ticks.push(tick);
  const y = value => 3.2 + 153.6 * Number((end - value) * 1_000_000n / (end - start)) / 1_000_000;
  return { ticks, y };
}

// A horizontal segment carries the last known balance across a gap. It never
// adds a tooltip, a measured point or a transaction for the missing days.
export function balanceTrace(model) {
  const trace = [];
  let previous = model.carry;
  if (previous) trace.push(previous);
  for (const point of model.line) {
    if (previous && point.day > previous.day + 1) {
      trace.push({ x: point.x - 100 / model.span, value: previous.value });
    }
    trace.push(point);
    previous = point;
  }
  if (previous && previous.x < 100 && model.span) trace.push({ x: 100, value: previous.value });
  return trace;
}

// Missing days bound the viewport but are never observations or zero balances.
export function chartWindow(rows, start, end) {
  if (!rows.length) return rows;
  const missing = [start, end].filter((date, index, bounds) =>
    date && bounds.indexOf(date) === index && !rows.some(row => row.date === date));
  return missing.length ? [...rows, ...missing.map(date => ({ date, resources: [] }))] : rows;
}

export function projectHistoryChart(rows, resource, metric) {
  return projectHistorySeries(rows, row => row.resources.find(entry => entry.id === resource)?.[metric], metric === 'delta');
}

export function projectHistoryCounter(rows, field) {
  return projectHistorySeries(rows, row => row[field], true);
}

export function projectHistoryResources(rows, resource, showBalance, showChange, before = null) {
  const balances = showBalance ? projectHistoryChart(rows, resource, 'balance') : null;
  const amounts = new Map();
  if (showChange) {
    for (const row of rows) {
      const entry = row.resources.find(entry => entry.id === resource);
      if (entry?.balance != null) amounts.set(Date.parse(row.date) / DAY, BigInt(entry.balance));
    }
  }
  const changes = showChange ? projectHistorySeries(rows, row => {
    const delta = row.resources.find(entry => entry.id === resource)?.delta;
    if (delta == null || BigInt(delta) !== 0n) return delta;
    const day = Date.parse(row.date) / DAY;
    return amounts.has(day) && amounts.has(day - 1) ? amounts.get(day) - amounts.get(day - 1) : delta;
  }, true) : null;
  const source = changes ?? balances;
  if (!source) return null;

  const value = before?.resources.find(entry => entry.id === resource)?.balance;
  const carry = balances && balances.points[0].x > 0 && source.span && value != null
    ? { day: Date.parse(source.start) / DAY, x: 0, value: BigInt(value) } : null;
  const low = [source, balances].reduce((min, row) => row && row.low < min ? row.low : min, carry?.value ?? source.low);
  const high = [source, balances].reduce((max, row) => row && row.high > max ? row.high : max, carry?.value ?? source.high);
  const scale = value => chartY(value, low, high);
  const rescale = point => ({ ...point, y: scale(point.value) });
  return {
    ...source, low, high, carry, zero: scale(0n),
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

export function fillTradeChartMonths(flows, start, end, now = new Date()) {
  if (!flows.length) return [];
  const monthIndex = period => Number(period.slice(0, 4)) * 12 + Number(period.slice(5, 7)) - 1;
  const current = now.getFullYear() * 12 + now.getMonth();
  const latest = monthIndex(flows[0].period);
  const bound = end ? Math.min(current, monthIndex(end)) : current;
  const last = start || end ? Math.max(latest, bound) : latest;
  // Match Electron's 24-month window without expanding an entire long archive.
  const first = Math.max(last - 23, monthIndex(start || flows.at(-1).period));
  if (last < first) return [];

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
