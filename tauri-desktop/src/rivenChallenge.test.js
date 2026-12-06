import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { describeRivenChallenge } from './rivenChallenge.js';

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
