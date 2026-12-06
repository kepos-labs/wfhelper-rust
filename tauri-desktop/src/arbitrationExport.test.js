import test from 'node:test';
import assert from 'node:assert/strict';
import {
  arbitrationExportGroups, arbitrationSlotKey, selectedArbitrationSlots,
} from './arbitrationExport.js';

test('shared slots stay exact across pages and are ordered by the chosen display time zone', () => {
  const first = { epochMs: Date.parse('2026-12-06T22:00Z'), nodeId: 'SolNode1', node: 'Same' };
  const second = { ...first, nodeId: 'SolNode2' };
  const midnight = { epochMs: Date.parse('2026-12-06T23:00Z'), nodeId: 'SolNode1', node: 'Same' };
  const expired = { ...first, epochMs: first.epochMs - 3_600_000 };
  const selected = new Set([first, second, midnight, expired].map(arbitrationSlotKey));
  const slots = selectedArbitrationSlots([midnight, second, first, first], selected);
  assert.deepEqual(slots, [first, second, midnight]);

  const groups = arbitrationExportGroups(slots, 'Europe/Paris');
  assert.equal(groups.length, 2);
  assert.deepEqual(groups.map(group => group.rows.length), [2, 1]);
  assert.match(groups[0].day, /6 déc/i);
  assert.match(groups[1].day, /7 déc/i);
  assert.deepEqual(groups.flatMap(group => group.rows.map(row => row.time)), ['23:00', '23:00', '00:00']);
});
