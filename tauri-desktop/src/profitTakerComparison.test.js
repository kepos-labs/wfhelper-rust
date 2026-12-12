import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { profitTakerBaselines, profitTakerComparison, profitTakerPersonalBest, profitTakerPhaseRows, profitTakerTime } from './profitTakerComparison.js';

test('les chronos de part et d’autre de la minute restent distincts', () => {
  assert.equal(profitTakerTime(119.999), '1:59.999');
  assert.equal(profitTakerTime(120.001), '2:00.001');
  assert.equal(profitTakerTime(119.9999), '2:00.000');
  assert.equal(profitTakerTime(null), '—');
});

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
  const current = run('one', 2);
  const baseline = run('two', 2);
  baseline.duration = 41.5;
  baseline.timings.phases = [{ index: 3, total: 12 }, { index: 1, total: 0 }];
  const result = profitTakerComparison(current, baseline);
  const row = (label) => result.find(value => value.label === label);
  assert.equal(row('Total').difference, -1.5);
  assert.equal(row('Total').relative, -1.5 / 41.5);
  assert.equal(row('Boucliers').difference, 0);
  assert.deepEqual(row('Phase 1'), { label: 'Phase 1', current: 5, previous: 0, difference: 5, relative: null });
  assert.deepEqual(row('Phase 4'), { label: 'Phase 4', current: 15, previous: null, difference: null, relative: null });
});

test('personal ranks count only compatible recorded squads, preserve ties and make zero percentages unknown', () => {
  const withDuration = (id, squad, duration, exclusion = null) => ({ ...run(id, squad, exclusion), duration });
  const a = withDuration('a', 2, 35);
  const tie = withDuration('tie', 2, 35);
  const slower = withDuration('slower', 2, 42);
  const unknown = withDuration('unknown', null, 3);
  const all = [a, tie, slower, withDuration('solo', 1, 2), withDuration('migrated', 2, 3, 'Migration'),
    unknown, { ...withDuration('dup', 2, 1), duplicate: true }];
  const first = profitTakerPersonalBest(all, a);
  const third = profitTakerPersonalBest(all, slower);
  assert.deepEqual(first[0], { label:'Total', current:35, rank:1, poolSize:3, reference:'Partie suivante', change:0 });
  assert.deepEqual(third[0], { label:'Total', current:42, rank:3, poolSize:3, reference:'Meilleure partie', change:.2 });
  assert.equal(first.find(row => row.label === 'Boucliers').change, null);
  assert.deepEqual(profitTakerPersonalBest(all, { ...a, id: 'outside' }), []);
  assert.deepEqual(profitTakerPersonalBest(all, unknown), []);
  assert.deepEqual(profitTakerBaselines([unknown, { ...unknown, id:'other' }], unknown), []);
});

test('elapsed phase timestamps include reliable flight and stop permanently at a missing or ambiguous phase', () => {
  const full = { flight: 5, phases: [{ index: 4, total: 14 }, { index: 1, total: 10 },
    { index: 3, total: 9 }, { index: 2, total: 7 }] };
  assert.deepEqual(profitTakerPhaseRows(full).map(row => row.elapsed), [15, 22, 31, 45]);
  const missing = { ...full, phases: full.phases.filter(phase => phase.index !== 2) };
  assert.deepEqual(profitTakerPhaseRows(missing).map(row => row.elapsed), [15, null, null, null]);
  assert.equal(profitTakerPhaseRows(missing)[2].phase.total, 9);
  const duplicate = { ...full, phases: [...full.phases, { index: 1, total: 10 }] };
  assert.deepEqual(profitTakerPhaseRows(duplicate).map(row => row.elapsed), [null, null, null, null]);
  assert.deepEqual(profitTakerPhaseRows({ ...full, flight_unreliable:true }).map(row => row.elapsed), [null, null, null, null]);
  assert.deepEqual(profitTakerPhaseRows({ ...full, exclusion:'Trajet estimé' }).map(row => row.elapsed), [null, null, null, null]);
  assert.equal(profitTakerPhaseRows({ ...full, flight:0 })[0].elapsed, 10);
});
