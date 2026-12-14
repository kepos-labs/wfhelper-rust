import assert from 'node:assert/strict';
import test from 'node:test';
import { balanceTrace, chartScale, chartWindow, fillTradeChartMonths, projectHistoryChart, projectHistoryCounter, projectHistoryResources, summarizeHistoryCounter, visibleChart } from './historyChart.js';

const row = (date, balance) => ({ date, resources: [{ id: 'plat', balance }] });

test('flat balances keep their samples but only the first and changed dates have dots', () => {
  const rows = ['577', '577', '500', '500'].map((balance, index) => ({
    date: `2026-03-0${index + 1}`, resources: [{ id: 'plat', balance, delta: '0' }],
  }));
  for (const changes of [true, false]) {
    const model = visibleChart(rows, 'plat', null, true, changes, false);
    assert.deepEqual(model.markers.map(point => point.date), ['2026-03-01', '2026-03-03']);
    assert.equal(model.line.length, 4);
  }
  assert.deepEqual(visibleChart(rows, 'plat', null, false, true, true).markers, []);
});

test('hiding activity retains its calendar without leaving stale bars or tooltip samples', () => {
  const rows = chartWindow([{ date: '2026-03-04', trades: '5' }], '2026-03-01', '2026-03-31');
  const hidden = visibleChart(rows, null, 'trades', true, false, false);
  assert.equal(hidden.span, 30);
  assert.deepEqual(hidden.bars, []);
  assert.deepEqual(hidden.line, []);
  assert.deepEqual(chartScale(hidden, false).ticks, [1n, 0n]);
  assert.equal(visibleChart(rows, null, 'trades', false, true, false).bars[0].value, 5n);
  const zero = [row('2026-03-04', '0')];
  assert.equal(visibleChart(zero, 'plat', null, true, true, false), null);
  assert.deepEqual(visibleChart(zero, 'plat', null, true, true, true).line, []);
});

test('a prior balance seeds the trace but only consecutive readings can explain a zero delta', () => {
  const rows = chartWindow([row('2026-03-04', '30'), row('2026-03-03', '45')], '2026-03-01', '2026-03-04');
  for (const entry of rows.flatMap(r => r.resources)) entry.delta = '0';
  const model = projectHistoryResources(rows, 'plat', true, true, row('2026-02-26', '60'));
  assert.deepEqual(balanceTrace(model).map(p => p.value), [60n, 60n, 45n, 30n]);
  assert.equal(model.high, 60n);
  assert.equal(model.line.length, 2);
  assert.deepEqual(model.bars.map(p => p.value), [0n, -15n]);
});

test('balance carry ends before the next observation and never creates measured values', () => {
  const model = projectHistoryResources(chartWindow([
    row('2026-03-01', '40'), row('2026-03-04', '0'),
  ], '2026-03-01', '2026-03-05'), 'plat', true, true);
  assert.deepEqual(balanceTrace(model).map(p => [p.x, p.value]), [[0, 40n], [50, 40n], [75, 0n], [100, 0n]]);
  assert.equal(model.line.length, 2);
  assert.deepEqual(model.bars, []);
});

test('resource axes keep the zero line and bound negative changes at both densities', () => {
  const bounds = { low: -10n, high: 45n };
  assert.deepEqual(chartScale(bounds, false).ticks, [60n, 40n, 20n, 0n, -20n]);
  assert.deepEqual(chartScale(bounds, true).ticks, [50n, 40n, 30n, 20n, 10n, 0n, -10n]);
  assert.deepEqual(chartScale({ low: 0n, high: 0n }, false).ticks, [1n, 0n]);
});

test('a sparse resource chart spans the requested dates without inventing endpoint stock', () => {
  const rows = chartWindow([row('2026-03-30', '40')], '2026-03-01', '2026-03-31');
  const model = projectHistoryResources(rows, 'plat', true, true);
  assert.equal(model.span, 30);
  assert.equal(model.line.length, 1);
  assert.equal(model.line[0].x, 2900 / 30);
  assert.deepEqual(model.bars, []);
  assert.equal(projectHistoryCounter(rows, 'trades'), null);
});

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

test('a balance and a change share the labelled axis without treating missing values as zero', () => {
  const rows = [
    { date: '2026-01-01', resources: [{ id: 'plat', balance: '200', delta: '-50' }] },
    { date: '2026-01-02', resources: [{ id: 'plat', balance: null, delta: '0' }] },
    { date: '2026-01-03', resources: [{ id: 'plat', balance: '250', delta: null }] },
  ];
  const model = projectHistoryResources(rows, 'plat', true, true);
  assert.deepEqual([model.low, model.high, model.zero], [-50n, 250n, 83.34]);
  assert.deepEqual(model.bars.map(({ value, y }) => [value, y]), [[-50n, 100], [0n, 83.34]]);
  assert.deepEqual(model.line.map(({ value, date }) => [value, date]), [[200n, '2026-01-01'], [250n, '2026-01-03']]);
  assert.deepEqual(model.paths.map(path => path.length), [1, 1]);
  assert.equal(projectHistoryResources(rows, 'plat', false, false), null);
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

test('the monthly ledger chart includes empty calendar months across a year boundary', () => {
  const february = { period: '2026-02', received: 45n, spent: 36n, balance: 9n };
  assert.deepEqual(fillTradeChartMonths([february], '2025-12-29', '2026-02-02', new Date(2026, 1, 2)), [
    { period: '2025-12', received: 0n, spent: 0n, balance: 0n },
    { period: '2026-01', received: 0n, spent: 0n, balance: 0n },
    february,
  ]);
  assert.deepEqual(fillTradeChartMonths([], '2025-12-29', '2026-02-02'), []);
});

test('a long archive keeps the latest 24 months in order and excludes empty future months', () => {
  const sale = { period: '2025-01', balance: 9007199254740993n };
  const months = fillTradeChartMonths([sale], '1990-01-01', '2030-01-01', new Date(2026, 11, 1));
  assert.equal(months.length, 24);
  assert.equal(months[0], sale);
  assert.equal(months.at(-1).period, '2026-12');
});
