import assert from 'node:assert/strict';
import test from 'node:test';
import { filterFissures, normalizeFissureMode } from './worldFissures.js';

test('standard modes exclude both storms and Railjack includes both difficulties', () => {
  const rows = [
    { node: 'normal', mode: 'Normale', tier: 'Axi', end: 15_000 },
    { node: 'steel', mode: 'Route de l’Acier', tier: 'Lith', end: 15_000 },
    { node: 'storm', mode: 'Tempête du Néant', tier: 'Axi', end: 15_000 },
    { node: 'hard storm', mode: 'Tempête · Route de l’Acier', tier: 'Lith', end: 15_000 },
  ];
  const names = (mode, era) => filterFissures(rows, mode, era, 10_000).map(row => row.node);
  assert.deepEqual(names('all', ''), ['steel', 'normal']);
  assert.deepEqual(names('normal', ''), ['normal']);
  assert.deepEqual(names('steel', ''), ['steel']);
  assert.deepEqual(names('railjack', ''), ['hard storm', 'storm']);
  assert.deepEqual(names('railjack', 'Axi'), ['storm']);
  assert.equal(normalizeFissureMode('bad saved value'), 'normal');
});

test('tier ordering precedes expiry and cutoff excludes a fissure about to expire', () => {
  const rows = [
    { node: 'Axi later', mode: 'Normale', tier: 'Axi', end: 22_000 },
    { node: 'Axi earlier', mode: 'Normale', tier: 'Axi', end: 20_000 },
    { node: 'Near deadline', mode: 'Normale', tier: 'Lith', end: 11_500 },
    { node: 'Lith later', mode: 'Normale', tier: 'Lith', end: 25_000 },
  ];
  assert.deepEqual(filterFissures(rows, 'all', '', 10_000).map(row => row.node), [
    'Lith later', 'Axi earlier', 'Axi later',
  ]);
  assert.equal(filterFissures(rows, 'all', '', 9_999)[0].node, 'Near deadline');
});
