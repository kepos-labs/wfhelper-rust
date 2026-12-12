import assert from 'node:assert/strict';
import test from 'node:test';
import { arbitrationOutcome, dashboardTrades, latestHistoryRows } from './dashboardHistory.js';
import { summarizeTradeMonth } from './tradeSummary.js';

test('le tableau de bord conserve les dates ISO du registre et les dates en millisecondes', () => {
  const rows = [
    { date: '2026-12-10T12:00:00+01:00', kind: 'Vente', platinum: '50' },
    { date: Date.UTC(2026, 11, 10, 10), kind: 'Achat', platinum: '12' },
    { date: '99', kind: 'Achat', platinum: '100' },
  ];
  const trades = dashboardTrades({ rows });
  assert.equal(summarizeTradeMonth(trades.rows, '2026-12').balance, 38n);
  assert.deepEqual(latestHistoryRows(trades, 3).map(row => row.date),
    [Date.UTC(2026, 11, 10, 11), rows[1].date]);
  assert.equal(rows[0].date, '2026-12-10T12:00:00+01:00');
  assert.equal(dashboardTrades(null), null);
});

test('latest summaries use valid chronology without changing the existing history snapshot', () => {
  const rows = [{ date: 2, id: 'B' }, { date: 3, id: 'C' }, { date: '99', id: 'bad' }, { date: 1, id: 'A' }];
  assert.deepEqual(latestHistoryRows({ rows }, 2).map((row) => row.id), ['C', 'B']);
  assert.deepEqual(rows.map((row) => row.id), ['B', 'C', 'bad', 'A']);
  assert.deepEqual(latestHistoryRows(null), []);
});

test('an aborted or truncated arbitration is never labelled completed', () => {
  assert.equal(arbitrationOutcome({ complete: true, truncated: true }), 'Journal incomplet');
  assert.equal(arbitrationOutcome({ complete: true, aborted: true }), 'Abandonné');
  assert.equal(arbitrationOutcome({ complete: false }), null);
  assert.equal(arbitrationOutcome({ complete: true }), 'Terminé');
});
