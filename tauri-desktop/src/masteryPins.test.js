import { deepEqual, equal } from 'node:assert/strict';
import test from 'node:test';
import { decodeMasteryPins, masteredPins, restoreMasteryPins, toggleMasteryPin } from './masteryPins.js';

test('reads legacy pins and keeps only valid exemptions for present pins', () => {
  const legacy = decodeMasteryPins('["first","first",null,"other"]');
  deepEqual(legacy, { ids: ['first', 'other'], keep: [] });
  deepEqual(decodeMasteryPins('{"ids":["first"],"keep":["absent","first","first"]}'), { ids: ['first'], keep: ['first'] });
});

test('drops only confirmed mastered rows with usable inventory and preserves exempt pins', () => {
  const saved = { ids: ['unknown', 'complete', 'keep', 'open'], keep: ['keep'] };
  const rows = [
    { id: 'complete', name: 'Complete', mastered: true },
    { id: 'keep', name: 'Keep', mastered: true },
    { id: 'open', name: 'Open', mastered: false },
  ];
  deepEqual(masteredPins(saved, rows, false), []);
  deepEqual(masteredPins(saved, rows, true), [rows[0]]);
  const restored = restoreMasteryPins({ ids: ['unknown', 'keep', 'open'], keep: ['keep'] }, ['complete']);
  deepEqual(restored, { ids: ['unknown', 'keep', 'open', 'complete'], keep: ['keep', 'complete'] });
  deepEqual(masteredPins(decodeMasteryPins(JSON.stringify(restored)), rows, true), []);
});

test('an explicit mastered pin stays and undo respects the cap without removing other goals', () => {
  const ids = Array.from({ length: 199 }, (_, i) => String(i));
  const saved = restoreMasteryPins({ ids, keep: ['0'] }, ['restored', 'no room']);
  equal(saved.ids.length, 200);
  equal(saved.ids.at(-1), 'restored');
  deepEqual(saved.keep, ['0', 'restored']);
  equal(toggleMasteryPin(saved, 'no room', false), null);
  const removed = toggleMasteryPin(saved, 'restored', true);
  deepEqual(removed, { ids, keep: ['0'] });
  deepEqual(toggleMasteryPin({ ids: [], keep: [] }, 'mastered', true),
    { ids: ['mastered'], keep: ['mastered'] });
});
