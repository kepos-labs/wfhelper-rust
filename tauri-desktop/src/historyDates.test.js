import assert from 'node:assert/strict';
import test from 'node:test';
import { dayInRange, dayKey, historyRange } from './historyDates.js';

test('Rolling ranges include the end date and subtract calendar days across a year boundary', () => {
  const { from, to } = historyRange(30, new Date(2026, 0, 10, 0, 5));
  assert.deepEqual({ from, to }, { from: '2025-12-12', to: '2026-01-10' });
  assert.equal(dayInRange(from, from, to), true);
  assert.equal(dayInRange(to, from, to), true);
  assert.equal(dayInRange('2025-12-11', from, to), false);
  assert.equal(dayInRange('2026-01-11', from, to), false);
});

test('UTC histories select the current UTC year and respect leap day', () => {
  const now = new Date('2024-03-01T00:05:00Z');
  assert.deepEqual(historyRange(2, now, true), { from: '2024-02-29', to: '2024-03-01' });
  assert.deepEqual(historyRange('ytd', now, true), { from: '2024-01-01', to: '2024-03-01' });
  assert.deepEqual(historyRange('lastYear', now, true), { from: '2023-01-01', to: '2023-12-31' });
  assert.equal(dayKey(now, true), '2024-03-01');
});
