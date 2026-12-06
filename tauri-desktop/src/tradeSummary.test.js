import assert from 'node:assert/strict';
import test from 'node:test';
import { compareTradeYears, groupTradeFlows, recentTradeDays, summarizeTradeMonth, summarizeTrades } from './tradeSummary.js';

test('Trade totals preserve exact platinum and do not count swaps as sales', () => {
  const totals = summarizeTrades([
    { kind: 'Vente', platinum: '9007199254740993' },
    { kind: 'Achat', platinum: '4' },
    { kind: 'Échange', platinum: '95' },
  ]);
  assert.deepEqual(totals, {
    received: 9007199254740993n, spent: 4n, balance: 9007199254740989n, volume: 9007199254740997n,
    sales: 1, purchases: 1, swaps: 1,
  });
});

test('Trade flows preserve exact platinum and use the same local calendar as the filters', () => {
  const date = (year, month, day, hour) => new Date(year, month - 1, day, hour).toISOString();
  const rows = [
    { date: date(2026, 12, 1, 0), kind: 'Achat', platinum: '1' },
    { date: date(2026, 11, 30, 23), kind: 'Vente', platinum: '9007199254740993' },
    { date: date(2026, 11, 30, 22), kind: 'Achat', platinum: '4' },
    { date: date(2026, 11, 30, 19), kind: 'Échange', platinum: '95' },
    { date: date(2026, 11, 29, 10), kind: 'Vente', platinum: '2' },
  ];
  const byDay = groupTradeFlows(rows);
  assert.deepEqual(byDay.map(row => [row.period, row.balance, row.transactions]), [
    ['2026-12-01', -1n, 1], ['2026-11-30', 9007199254740989n, 3], ['2026-11-29', 2n, 1],
  ]);
  assert.deepEqual(groupTradeFlows(rows, 'month').map(row => [row.period, row.balance, row.transactions]), [
    ['2026-12', -1n, 1], ['2026-11', 9007199254740991n, 4],
  ]);
  assert.deepEqual(groupTradeFlows([]), []);
});

test('Annual comparison includes leap day only where it exists and preserves exact imported amounts', () => {
  const date = (year, month, day, hour) => new Date(year, month - 1, day, hour).toISOString();
  const comparison = compareTradeYears([
    { date: date(2024, 3, 1, 0), kind: 'Vente', platinum: '1' },
    { date: date(2024, 2, 29, 23), kind: 'Vente', platinum: '9007199254740993' },
    { date: date(2024, 1, 1, 0), kind: 'Échange', platinum: '99' },
    { date: date(2023, 3, 1, 0), kind: 'Vente', platinum: '2' },
    { date: date(2023, 2, 28, 23), kind: 'Achat', platinum: '9007199254740993' },
    { date: date(2022, 12, 31, 23), kind: 'Vente', platinum: '3' },
  ], new Date(2024, 1, 29, 12));
  assert.equal(comparison.current.to, '2024-02-29');
  assert.equal(comparison.previous.to, '2023-02-28');
  assert.equal(comparison.current.balance, 9007199254740993n);
  assert.equal(comparison.previous.balance, -9007199254740993n);
  assert.equal(comparison.current.transactions, 2);
  assert.equal(comparison.previous.transactions, 1);
  assert.equal(comparison.balanceChange, 2000n);
  assert.equal(comparison.volumeChange, 0n);
});

test('Annual percentage remains unavailable without transactions in either span or with a zero baseline', () => {
  const date = (year) => new Date(year, 0, 1).toISOString();
  const received = { date: date(2026), kind: 'Vente', platinum: '9' };
  const previous = { date: date(2025), kind: 'Vente', platinum: '8' };
  const swap = { date: date(2025), kind: 'Échange', platinum: '0' };
  const now = new Date(2026, 0, 2);
  assert.equal(compareTradeYears([received, previous], now).balanceChange, 125n);
  assert.equal(compareTradeYears([received, swap], now).balanceChange, null);
  assert.equal(compareTradeYears([received], now).volumeChange, null);
  assert.equal(compareTradeYears([previous], now).volumeChange, null);
});

test('Recent local days cover the ten-day window across a year boundary and distinguish a swap-only day', () => {
  const now = new Date(2026, 0, 3, 10);
  const local = (year, month, day, hour) => new Date(year, month - 1, day, hour).toISOString();
  const sources = [
    { date: local(2025, 12, 24, 23), kind: 'Vente', platinum: '7' },
    { date: local(2025, 12, 25, 0), kind: 'Achat', platinum: '9007199254740993' },
    { date: local(2026, 1, 2, 23), kind: 'Échange', platinum: '99' },
    { date: local(2026, 1, 3, 0), kind: 'Vente', platinum: '40' },
    { date: local(2026, 1, 3, 8), kind: 'Achat', platinum: '10' },
    { date: local(2026, 1, 4, 0), kind: 'Vente', platinum: '20' },
  ];
  const days = recentTradeDays(sources, now);
  assert.equal(days.length, 10);
  assert.deepEqual(days.map(({ period, transactions, balance }) => [period, transactions, balance]), [
    ['2025-12-25', 1, -9007199254740993n],
    ['2025-12-26', 0, 0n], ['2025-12-27', 0, 0n], ['2025-12-28', 0, 0n], ['2025-12-29', 0, 0n],
    ['2025-12-30', 0, 0n], ['2025-12-31', 0, 0n], ['2026-01-01', 0, 0n], ['2026-01-02', 1, 0n],
    ['2026-01-03', 2, 30n],
  ]);
  assert.equal(days[8].swaps, 1);
  assert.equal(days[9].sales, 1);
  assert.equal(days[9].purchases, 1);
});

test('Dashboard monthly totals are local-calendar aggregates independent of recent-list count', () => {
  const local = (month, day, hour = 0) => new Date(2026, month - 1, day, hour).getTime();
  const rows = [
    { date: local(11, 30, 23), kind: 'Vente', platinum: '100' },
    { date: local(12, 1), kind: 'Vente', platinum: '9007199254740993' },
    { date: local(12, 23), kind: 'Achat', platinum: '4' },
    { date: local(12, 31, 23), kind: 'Échange', platinum: '0' },
    { date: local(12, 7), kind: 'Vente', platinum: '9' },
    { date: new Date(2027, 0, 1).getTime(), kind: 'Vente', platinum: '400' },
    { date: 'invalid', kind: 'Vente', platinum: '700' },
  ];
  const flow = summarizeTradeMonth(rows, '2026-12');
  assert.equal(flow.transactions, 4);
  assert.equal(flow.sales, 2);
  assert.equal(flow.purchases, 1);
  assert.equal(flow.swaps, 1);
  assert.equal(flow.received, 9007199254741002n);
  assert.equal(flow.spent, 4n);
  assert.equal(flow.balance, 9007199254740998n);
  assert.equal(summarizeTradeMonth(rows, '2026-10').transactions, 0);
});
