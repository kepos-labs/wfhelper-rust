import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { arbitrationAveragePool, arbitrationComparison } from './arbitrationComparison.js';

test('la comparaison distingue zéro, estimation et mesure absente', () => {
  const rows = arbitrationComparison([
    { duration: 180, vitus: 0, stats: { vitusPerMin: 2, saturationBuckets: [{ minCount: 0, seconds: 135 }, { minCount: 15, seconds: 45 }] } },
    { duration: 120, vitus: null, stats: { vitusPerMin: 1 } },
    { duration: 180, vitus: null },
  ]);
  const rate = rows.find(row => row.label === 'Vitus par minute');
  assert.deepEqual(rate.cells.map(cell => cell.value), [0, 1, null]);
  assert.equal(rate.cells[1].estimated, true);
  assert.equal(rate.mean, 0.5);
  assert.equal(rate.estimatedMean, true);
  assert.deepEqual(rows.find(row => row.format === 'percent').cells.map(cell => cell.value), [25, null, null]);
});

test('truncated logs cannot win or distort averages; unknown Vitus is distinct from a recorded zero', () => {
  const rows = arbitrationComparison([
    { duration: 120, drones: 4, enemies: 40, rotations: 2, vitus: null },
    { duration: 60, drones: 3, enemies: 12, rotations: 1, vitus: 0 },
    { duration: 60, drones: 10, enemies: 10, rotations: 0, vitus: 20, truncated: true },
  ]);
  const byLabel = (label) => rows.find((row) => row.label === label);
  assert.deepEqual(byLabel('Drones par minute').cells, [
    { value: 2, best: false }, { value: 3, best: true }, { value: 10, best: false },
  ]);
  assert.equal(byLabel('Drones par minute').mean, 2.5);
  assert.equal(byLabel('Ennemis par drone').cells[1].best, true);
  assert.equal(byLabel('Drones par rotation').cells[2].value, null);
  assert.deepEqual(byLabel('Essence de Vitus').cells, [
    { value: null, best: false }, { value: 0, best: false }, { value: 20, best: false },
  ]);
  assert.equal(byLabel('Essence de Vitus').mean, 0);
});

test('historical averages use the chosen pool while highlights compare only selected runs', () => {
  const first = { id: 'a', label: 'Hydron', type: 'defense', squad_size: 2, duration: 60, drones: 4 };
  const second = { id: 'b', label: 'Helene', type: 'defense', squad_size: 1, duration: 60, drones: 5 };
  const sameNode = { id: 'c', label: 'Hydron', type: 'survival', squad_size: 2, duration: 60, drones: 10 };
  const truncated = { ...first, id: 'd', truncated: true, drones: 50 };
  const selected = [first, second];
  const filtered = [second, truncated];
  const history = [first, second, sameNode, truncated];
  const pool = scope => arbitrationAveragePool(selected, filtered, history, scope);
  assert.deepEqual(pool('selection'), selected);
  assert.deepEqual(pool('filtered'), [second]);
  assert.deepEqual(pool('missionType'), [first, second]);
  assert.deepEqual(pool('node'), [first, sameNode]);
  assert.deepEqual(pool('squad'), [first, sameNode]);
  const drones = arbitrationComparison(selected, pool('node')).find(row => row.label === 'Drones par minute');
  assert.equal(drones.mean, 7);
  assert.deepEqual(drones.cells, [{ value: 4, best: false }, { value: 5, best: true }]);
});

test('missing reference node, mission type or squad size cannot form a group', () => {
  const unknown = { label: 'Arbitrage', type: null, squad_size: null };
  const known = { label: 'Hydron', type: 'defense', squad_size: 2 };
  const selected = [unknown, known];
  for (const scope of ['node', 'missionType', 'squad']) {
    assert.deepEqual(arbitrationAveragePool(selected, selected, selected, scope), []);
  }
  assert.equal(arbitrationComparison(selected, []).find(row => row.label === 'Drones').mean, null);
});
