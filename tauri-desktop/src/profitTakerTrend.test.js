import assert from 'node:assert/strict';
import test from 'node:test';
import { profitTakerTrend } from './profitTakerTrend.js';

test('Trend uses sorted elapsed time, rejects excluded chronos and retains valid zero durations', () => {
  const row = (id, date, duration, flight, exclusion = null) =>
    ({ id, date, duration, timings: { exclusion, flight } });
  const result = profitTakerTrend([
    row('third', 1300, 100, 18), row('first', 1000, 110, 0), row('second', 1100, 104, 15),
    row('abort', 2000, 0, 999, 'Abandonnée'), row('broken-date', NaN, 90, 8),
  ], ['duration', 'flight']);
  assert.deepEqual(result.runs.map(run => run.id), ['first', 'second', 'third']);
  assert.equal(result.ceiling, 110);
  assert.deepEqual(result.series[1].points.map(({ x, seconds }) => [x, seconds]), [[0, 0], [1 / 3, 15], [1, 18]]);
  assert.equal(result.max, 1300);
});

test('Trend handles equal timestamps and empty series without division by zero', () => {
  const first = { id: 'a', date: 1000, duration: 35, timings: { exclusion: null, shield: 0 } };
  const last = { ...first, id: 'b' };
  const same = profitTakerTrend([last, first], ['shield']);
  assert.deepEqual(same.series[0].points.map(({ id, x }) => [id, x]), [['a', .5], ['b', .5]]);
  assert.equal(profitTakerTrend([first], []).series.length, 0);
});
