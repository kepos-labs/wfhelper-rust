import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { describeRivenChallenge, groupVeiledRivens } from './rivenChallenge.js';

test('les défis communs restent groupés entre catégories sans inclure les piles', () => {
  const veil = (category, kind, required) => ({ filter: 'veiled', category, challenge: { kind, required } });
  const rifle = veil('Fusil', 'DJRandomizedHeadshot', 3);
  const pistol = veil('Pistolet', 'RandomizedHeadshot', 5);
  const caches = veil('Fusil', 'RandomizedFindCaches', 3);
  const unknown = { filter: 'veiled' };
  const groups = groupVeiledRivens([unknown, caches, rifle, pistol, { ...unknown, state: 'Pile voilée' }]);
  assert.deepEqual(groups.map(group => group.entries), [[rifle, pistol], [caches], [unknown]]);
});

test('known goals and constraints use exact identifiers and keep progress zero', () => {
  const result = describeRivenChallenge({
    kind: '/Lotus/Types/Challenges/Seasons/DJRandomizedHeadshot',
    complication: '/Lotus/Challenges/ResetOnDamageTaken',
    progress: 0,
    required: 3,
  });
  assert.deepEqual(result, {
    goal: 'Éliminer 3 ennemis par des tirs à la tête.',
    condition: 'Sans subir de dégâts', progress: 0, required: 3, fraction: 0,
  });
});

test('unknown challenges preserve identifiers without fabricating a target', () => {
  const result = describeRivenChallenge({
    kind: '/Lotus/Types/Challenges/Seasons/FutureRandomizedHeadshot',
    complication: 'constructor',
    progress: 4,
  });
  assert.equal(result.goal, 'Défi non répertorié · FutureRandomizedHeadshot');
  assert.equal(result.condition, 'Contrainte non répertoriée · constructor');
  assert.equal(result.fraction, null);
});
