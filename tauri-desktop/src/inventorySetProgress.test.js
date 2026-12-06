import assert from 'node:assert/strict';
import test from 'node:test';
import { compareInventorySetProgress, inventorySetProgress } from './inventorySetProgress.js';

test('counts distinct unfinished parts and retains exact missing copy quantities', () => {
  const { missingTypes, parts } = inventorySetProgress([
    { id: 'barrel', owned: '9007199254740992', required: '9007199254740993' },
    { id: 'blade', owned: '1', required: '3' },
    { id: 'handle', owned: '10', required: '1' },
  ]);
  assert.equal(missingTypes, 2);
  assert.deepEqual(parts.map(({ id, missing }) => [id, missing]), [
    ['barrel', 1n], ['blade', 2n], ['handle', 0n],
  ]);
});

test('ranks the nearest incomplete sets first and complete sets last', () => {
  const rows = [
    { name: 'Complete', missingTypes: 0 },
    { name: 'Two parts', missingTypes: 2 },
    { name: 'One part', missingTypes: 1 },
  ];
  assert.deepEqual(rows.sort(compareInventorySetProgress).map(({ name }) => name), [
    'One part', 'Two parts', 'Complete',
  ]);
  assert.equal(compareInventorySetProgress({ missingTypes: 0 }, { missingTypes: 0 }), 0);
});
