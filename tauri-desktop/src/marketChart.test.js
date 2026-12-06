import { test } from 'node:test';
import assert from 'node:assert/strict';
import { marketChart } from './marketChart.js';

const points = [
  { time: 0, median: 24, moving_average: 30, average_price: 27, volume: 20 },
  { time: 1, median: 25, moving_average: null, average_price: 28, volume: null },
  { time: 4, median: 30, moving_average: 40, average_price: 33, volume: 5 },
];

test('moving average preserves gaps and cannot share the volume scale', () => {
  const chart = marketChart(points, ['median', 'moving_average'], 120, 120);
  assert.deepEqual(chart.lines.map(line => line.segments.map(segment => segment.length)), [[3], [1, 1]]);
  assert.deepEqual(chart.volume.map(bar => bar.height), [30, 7.5]);
  assert.equal(chart.volume[1].x - chart.volume[0].x, 100);
  const volumePeakChanged = marketChart(points.map(p => ({ ...p, volume: p.volume * 20 })), ['median', 'moving_average'], 120, 120);
  assert.deepEqual(volumePeakChanged.lines, chart.lines);
});

test('switching average series respects supplied prices and does not plot missing observations', () => {
  const chart = marketChart(points, ['average_price'], 120, 120);
  assert.deepEqual(chart.lines.map(line => line.key), ['average_price']);
  assert.equal(chart.lines[0].segments[0].length, 3);
  assert.deepEqual(marketChart([{ ...points[0], average_price: null, volume: 0 }], ['average_price'], 120, 120), {
    volume: [], lines: [],
  });
});
