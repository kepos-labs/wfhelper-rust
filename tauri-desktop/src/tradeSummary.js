import { dayKey, historyRange } from './historyDates.js';

export function tradePeriod(date, granularity = 'day') {
  const day = dayKey(new Date(date));
  return granularity === 'month' ? day.slice(0, 7) : day;
}

export function groupTradeFlows(rows, granularity = 'day') {
  const groups = new Map();
  for (const row of rows) {
    const period = tradePeriod(row.date, granularity);
    if (!groups.has(period)) groups.set(period, []);
    groups.get(period).push(row);
  }
  return [...groups].sort(([a], [b]) => b.localeCompare(a)).map(([period, rows]) =>
    ({ period, transactions: rows.length, ...summarizeTrades(rows) }));
}

export function summarizeTrades(rows) {
  let received = 0n;
  let spent = 0n;
  let sales = 0;
  let purchases = 0;
  let swaps = 0;
  for (const { kind, platinum } of rows) {
    switch (kind) {
      case 'Vente':
        received += BigInt(platinum);
        sales++;
        break;
      case 'Achat':
        spent += BigInt(platinum);
        purchases++;
        break;
      case 'Échange':
        swaps++;
        break;
    }
  }
  return { received, spent, balance: received - spent, volume: received + spent, sales, purchases, swaps };
}

export function recentTradeDays(rows, now = new Date()) {
  const { from, to } = historyRange(10, now);
  const recent = rows.filter(row => {
    const day = tradePeriod(row.date);
    return day >= from && day <= to;
  });
  const grouped = new Map(groupTradeFlows(recent).map(day => [day.period, day]));
  const first = new Date(from + 'T00:00:00Z');
  return Array.from({ length: 10 }, (_, offset) => {
    const date = new Date(first);
    date.setUTCDate(date.getUTCDate() + offset);
    const period = dayKey(date, true);
    return grouped.get(period) ?? { period, transactions: 0, ...summarizeTrades([]) };
  });
}

export function summarizeTradeMonth(rows, month) {
  const included = rows.filter(row => Number.isSafeInteger(row.date) && row.date > 0
    && row.date <= 8.64e15 && tradePeriod(row.date, 'month') === month);
  return { ...summarizeTrades(included), transactions: included.length };
}

// Return tenths of a percentage point without rounding imported platinum to a Number.
function percentageChange(current, previous) {
  if (previous === 0n) return null;
  const denominator = previous < 0n ? -previous : previous;
  const change = (current - previous) * 1000n;
  return change < 0n
    ? -((-change + denominator / 2n) / denominator)
    : (change + denominator / 2n) / denominator;
}

export function compareTradeYears(rows, now = new Date()) {
  const currentRange = historyRange('ytd', now);
  const previousYear = now.getFullYear() - 1;
  const month = now.getMonth();
  const previousLastDay = new Date(previousYear, month + 1, 0).getDate();
  const previousRange = {
    from: `${previousYear}-01-01`,
    to: dayKey(new Date(previousYear, month, Math.min(now.getDate(), previousLastDay))),
  };
  const currentRows = [];
  const previousRows = [];
  for (const row of rows) {
    const day = tradePeriod(row.date);
    if (day >= currentRange.from && day <= currentRange.to) currentRows.push(row);
    else if (day >= previousRange.from && day <= previousRange.to) previousRows.push(row);
  }
  const current = { ...currentRange, ...summarizeTrades(currentRows), transactions: currentRows.length };
  const previous = { ...previousRange, ...summarizeTrades(previousRows), transactions: previousRows.length };
  const bothPeriods = current.transactions > 0 && previous.transactions > 0;
  return {
    current,
    previous,
    balanceChange: bothPeriods ? percentageChange(current.balance, previous.balance) : null,
    volumeChange: bothPeriods ? percentageChange(current.volume, previous.volume) : null,
  };
}
