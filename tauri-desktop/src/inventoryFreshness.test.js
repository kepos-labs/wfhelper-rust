import test from 'node:test';
import assert from 'node:assert/strict';
import { inventoryFreshness, inventoryOrigin } from './inventoryFreshness.js';

const source = { state: 'ready', last_import: 1800000000 };
const start = source.last_import * 1000;
test('the same snapshot becomes stale after one hour without a file event', () => {
  assert.equal(inventoryFreshness(source, start + 3600000).state, 'ready');
  assert.equal(inventoryFreshness(source, start + 3600001).state, 'old');
  assert.match(inventoryFreshness(source, start + 2 * 86400000).label, /2 j$/);
  for (const last_import of [null, undefined, source.last_import + 1]) {
    assert.equal(inventoryFreshness({ ...source, last_import }, start).state, 'unknown');
  }
});
test('a failed source switch identifies the accepted file and preserves the warning', () => {
  const prior = { ...source, state: 'previous', automatic: true,
    accepted_path: 'C:/Roaming/WFHelper/api-helper/inventory.json',
    path: 'C:/Roaming/lab.kepos.wfhelper/api-helper/inventory.json' };
  assert.match(inventoryOrigin(prior), /Electron/);
  assert.match(inventoryOrigin({ ...prior, accepted_path: prior.path }), /Rust/);
  assert.equal(inventoryFreshness(prior, start).state, 'previous');
  assert.equal(inventoryFreshness({ ...prior, state: 'unavailable' }, start).state, 'unavailable');
  assert.equal(inventoryFreshness({ ...prior, disabled: true }, start).state, 'disabled');
});
