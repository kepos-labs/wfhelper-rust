import test from 'node:test';
import assert from 'node:assert/strict';
import { ledgerSelection, newestFirst } from './tradeLedgerFilter.js';

test('combined search keeps the original period intact and never matches an archive by partner', () => {
  const rows = [
    { date: '2026-03-01T22:30:00Z', kind: 'Échange', partner: 'Test', items: [{ name: 'Rubedo' }] },
    { date: '2026-03-02T00:00:00+01:00', kind: 'Vente', partner: 'Test', items: [{ name: 'Rubedo' }] },
    { date: '2026-03-02T01:00:00Z', kind: 'Vente', items: [{ name: 'Autre', marketSlug: 'other' }] },
  ];
  assert.deepEqual(ledgerSelection(newestFirst(rows), ' ruBeDo ', '', true), [rows[1], rows[0]]);
  assert.deepEqual(ledgerSelection(rows, 'TEST', 'Vente', true), [rows[1]]);
  assert.deepEqual(ledgerSelection(rows, 'test', '', false), []);
  assert.deepEqual(ledgerSelection(rows, 'other', '', false), [rows[2]]);
  assert.equal(rows[0].kind, 'Échange');
});
