import { test } from 'node:test';
import assert from 'node:assert/strict';
import { marketChart } from './marketChart.js';

const layout = { left: 10, right: 110, priceTop: 10, priceBase: 70, volumeHeight: 30 };
const points = [
  { time: 0, median: 24, moving_average: 30, average_price: 27, volume: 20 },
  { time: 1, median: 25, moving_average: null, average_price: 28, volume: null },
  { time: 4, median: 30, moving_average: 40, average_price: 33, volume: 5 },
];

test('moving average preserves gaps and cannot share the volume scale', () => {
  const chart = marketChart(points, ['median', 'moving_average'], layout);
  assert.deepEqual(chart.lines.map(line => line.segments.map(segment => segment.length)), [[3], [1, 1]]);
  assert.deepEqual(chart.volume.map(bar => bar.height), [30, 7.5]);
  assert.equal(chart.volume[1].x - chart.volume[0].x, 100);
  const volumePeakChanged = marketChart(points.map(p => ({ ...p, volume: p.volume * 20 })), ['median', 'moving_average'], layout);
  assert.deepEqual(volumePeakChanged.lines, chart.lines);
});

test('switching average series respects supplied prices and does not plot missing observations', () => {
  const chart = marketChart(points, ['average_price'], layout);
  assert.deepEqual(chart.lines.map(line => line.key), ['average_price']);
  assert.equal(chart.lines[0].segments[0].length, 3);
  const empty = marketChart([{ ...points[0], average_price: null, volume: 0 }], ['average_price'], layout);
  assert.deepEqual(empty.volume, []);
  assert.deepEqual(empty.lines, []);
});

test('candle wicks and channel bounds share the price domain without changing volumes', () => {
  const data = points.map(point => ({ ...point, candle: [22, 29, 12, 49], channel: [8, 41] }));
  const chart = marketChart(data, ['median'], layout);
  assert.ok(chart.low < 8 && chart.high > 49);
  const first = chart.candles[0];
  assert.equal(first.rising, true);
  assert.equal(first.x, chart.positions[0]);
  assert.ok(first.top < first.body && first.body + first.height < first.bottom);
  assert.deepEqual(chart.volume, marketChart(points, ['median'], layout).volume);
});

test('a missing interval separates channel segments and does not invent a candle', () => {
  const data = Array.from({ length: 5 }, (_, time) => time === 2 ? { time, median: 7 }
    : { time, median: 7, candle: [8, 6, 4, 9], channel: [3, 10] });
  const chart = marketChart(data, ['median'], layout);
  assert.equal(chart.bands.length, 2);
  assert.deepEqual(chart.candles.map(c => c.x), [10, 35, 85, 110]);
  assert.ok(chart.candles.every(c => !c.rising));
});
