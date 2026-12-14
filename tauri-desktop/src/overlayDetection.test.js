import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { readOverlayDetection, saveOverlayDetection } from './overlayDetection.js';

test('a fresh profile enables both detections and reopening preserves explicit opt-outs', () => {
  const data = new Map();
  const browser = { localStorage: { getItem: key => data.get(key), setItem: (key, value) => data.set(key, value) } };
  assert.deepEqual(readOverlayDetection(browser), { autoTrigger: true, autoScale: true, scale: 100 });
  const off = { autoTrigger: false, autoScale: false, scale: 73 };
  assert.equal(saveOverlayDetection(off, browser), true);
  assert.deepEqual(readOverlayDetection(browser), off);
  saveOverlayDetection({ ...off, autoScale: true }, browser);
  assert.deepEqual(readOverlayDetection(browser), { autoTrigger: false, autoScale: true, scale: 73 });
});

test('invalid manual scale cannot break startup or silently enable a disabled trigger', () => {
  for (const scale of [49, 101, 88.5, '85', null]) {
    const browser = { localStorage: { getItem: () => JSON.stringify({ scale, autoTrigger: false }) } };
    assert.deepEqual(readOverlayDetection(browser), { autoTrigger: false, autoScale: true, scale: 100 });
  }
  const blocked = { get localStorage() { throw new Error('unavailable'); } };
  assert.equal(saveOverlayDetection({ autoTrigger: false }, blocked), false);
  assert.deepEqual(readOverlayDetection(blocked), { autoTrigger: true, autoScale: true, scale: 100 });
});
