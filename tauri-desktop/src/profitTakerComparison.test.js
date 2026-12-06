import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { profitTakerBaselines, profitTakerComparison } from './profitTakerComparison.js';

const run = (id, squad_size, exclusion = null) => ({
  id, squad_size, duration: 40,
  timings: { exclusion, flight: 5, shield: 0, phases: [{ index: 4, total: 15 }, { index: 1, total: 5 }] },
});

test('only eligible, distinct runs with the same observed squad size are offered', () => {
  const current = run('main', 2);
  const incomplete = run('broken', 2, 'Incomplète');
  const match = run('match', 2);
  const candidates = [current, incomplete, run('solo', 1), run('unknown', null), match];
  assert.deepEqual(profitTakerBaselines(candidates, current), [match]);
  assert.deepEqual(profitTakerBaselines(candidates, incomplete), []);
  assert.deepEqual(profitTakerComparison(current, incomplete), []);
});

test('phase gaps and zero times remain distinct when comparing signed deltas', () => {
  const current = run('one', null);
  const baseline = run('two', null);
  baseline.duration = 41.5;
  baseline.timings.phases = [{ index: 3, total: 12 }, { index: 1, total: 0 }];
  const result = profitTakerComparison(current, baseline);
  const row = (label) => result.find(value => value.label === label);
  assert.equal(row('Total').difference, -1.5);
  assert.equal(row('Boucliers').difference, 0);
  assert.deepEqual(row('Phase 1'), { label: 'Phase 1', current: 5, previous: 0, difference: 5 });
  assert.deepEqual(row('Phase 4'), { label: 'Phase 4', current: 15, previous: null, difference: null });
});
