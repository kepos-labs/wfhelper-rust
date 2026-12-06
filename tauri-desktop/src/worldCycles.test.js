import assert from 'node:assert/strict';
import test from 'node:test';
import { cycleDisplay } from './worldCycles.js';

test('a known phase identifies its successor and stops at the exact published expiry', () => {
  const cetus = { kind: 'cetus', phase: 'Day', start: 1000, end: 101_000 };
  assert.deepEqual(cycleDisplay(cetus, 81_000), { phase: 'Jour', next: 'Nuit', time: '20 s', urgent: false });
  assert.deepEqual(cycleDisplay(cetus, 81_001), { phase: 'Jour', next: 'Nuit', time: '20 s', urgent: true });
  assert.equal(cycleDisplay(cetus, 100_999).time, '1 s');
  assert.equal(cycleDisplay(cetus, 101_000), null);
});

test('Duviri follows the published next state and an unrecognized phase does not invent a transition', () => {
  const duviri = { kind: 'duviri', phase: 'Joy', nextPhase: 'Anger', start: 1000, end: 101_000 };
  assert.deepEqual(cycleDisplay(duviri, 99_000), { phase: 'Joie', next: 'Colère', time: '2 s', urgent: false });
  assert.equal(cycleDisplay({ ...duviri, nextPhase: null }, 99_000).next, null);
  assert.equal(cycleDisplay({ ...duviri, kind: 'vallis', phase: 'Unknown' }, 99_000).next, null);
});
