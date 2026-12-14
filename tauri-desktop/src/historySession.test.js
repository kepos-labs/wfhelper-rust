import assert from 'node:assert/strict';
import test from 'node:test';
import { localSession } from './historySession.js';

test('session chooses only today’s local row and preserves observed zero', () => {
  const today = new Date(2026, 11, 6, 23, 59);
  const tomorrow = new Date(2026, 11, 7, 0, 0);
  const row = { date: '2026-12-06', resources: [
    { id: 'credits', label: 'Crédits', balance: '125', delta: '0' },
    { id: 'aya', label: 'Aya', balance: '3', delta: '-2' },
  ], relics: '0', trades: null };
  const history = { basis: 'Jours locaux', rows: [{ date: '2026-12-05' }, row] };
  assert.deepEqual(localSession(history, today), row);
  assert.equal(localSession(history, tomorrow), null);
  assert.equal(localSession({ ...history, basis: 'Jours UTC' }, today), null);
  assert.equal(localSession(null, today), null);
});
