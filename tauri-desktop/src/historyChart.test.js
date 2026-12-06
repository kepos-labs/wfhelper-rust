import assert from 'node:assert/strict';
import test from 'node:test';
import { projectHistoryChart, projectHistoryCounter, summarizeHistoryCounter } from './historyChart.js';

const row = (date, balance) => ({ date, resources: [{ id: 'plat', balance }] });

test('Balance charts preserve large adjacent integers and break across missing days', () => {
  const model = projectHistoryChart([
    row('2026-01-05', '9007199254740994'),
    row('2026-01-03', null),
    row('2026-01-02', '9007199254740993'),
    row('2026-01-01', '9007199254740992'),
  ], 'plat', 'balance');
  assert.deepEqual(model.points.map(({ x, y }) => [x, y]), [[0, 100], [25, 50], [100, 0]]);
  assert.deepEqual(model.paths.map(path => path.length), [2, 1]);
  assert.equal(model.low, 9007199254740992n);
});

test('A measured zero stays visible and missing balances are never fabricated', () => {
  assert.equal(projectHistoryChart([row('2026-01-01', null)], 'plat', 'balance'), null);
  const model = projectHistoryChart([row('2026-01-01', '0')], 'plat', 'balance');
  assert.equal(model.points[0].value, 0n);
});

test('daily counters preserve large totals, measured zeros and missing dates', () => {
  const rows = [
    { date: '2024-03-01', relics: '9007199254740993', trades: null },
    { date: '2024-02-29', relics: null, trades: null },
    { date: '2024-02-28', relics: '0' },
    { date: '2024-02-27', relics: '10' },
  ];
  assert.deepEqual(summarizeHistoryCounter(rows, 'relics'), { total: 9007199254741003n, known: 3 });
  assert.deepEqual(summarizeHistoryCounter(rows, 'trades'), { total: null, known: 0 });
  const model = projectHistoryCounter(rows, 'relics');
  assert.equal(model.span, 3);
  assert.deepEqual(model.points.map(({ date, value }) => [date, value]), [
    ['2024-02-27', 10n], ['2024-02-28', 0n], ['2024-03-01', 9007199254740993n],
  ]);
  assert.deepEqual(model.paths.map(path => path.length), [2, 1]);
});
