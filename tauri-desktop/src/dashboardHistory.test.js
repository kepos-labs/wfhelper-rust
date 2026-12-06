import assert from 'node:assert/strict';
import test from 'node:test';
import { arbitrationOutcome, latestHistoryRows } from './dashboardHistory.js';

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
