import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { eligibleArbitrationRun, matchesArbitrationRuns } from './arbitrationRunFilters.js';
import { arbitrationAveragePool, arbitrationComparison } from './arbitrationComparison.js';

const defaults = { vitus: null, rotations: null, minutes: null, source: 'all', showDuplicates: false };
const known = { id: 'known', vitus: 0, rotations: 2, duration: 90, source: 'imported', type: 'defense' };

test('arbitration history facets combine inclusive thresholds, provenance and explicit zero', () => {
  const criteria = { ...defaults, vitus: 0, rotations: 2, minutes: 1.5, source: 'imported' };
  assert.equal(matchesArbitrationRuns(known, criteria), true);
  assert.equal(matchesArbitrationRuns({ ...known, vitus: null }, criteria), false);
  assert.equal(matchesArbitrationRuns({ ...known, duration: 89.99 }, criteria), false);
  assert.equal(matchesArbitrationRuns({ ...known, source: null }, criteria), false);
  assert.equal(matchesArbitrationRuns({ ...known, vitus: null, source: null }, defaults), true);
});

test('visible duplicate does not affect filtered or whole-history arbitration references', () => {
  const duplicate = { ...known, id: 'dup', duration: 600, duplicate: true };
  const clean = { ...known, id: 'clean', duration: 30 };
  assert.equal(matchesArbitrationRuns(duplicate, defaults), false);
  assert.equal(matchesArbitrationRuns(duplicate, { ...defaults, showDuplicates: true }), true);
  assert.equal(eligibleArbitrationRun(duplicate), false);
  assert.equal(eligibleArbitrationRun({ ...clean, truncated: true }), false);
  const runs = [known, clean, duplicate];
  assert.deepEqual(arbitrationAveragePool([known, clean], runs, runs, 'missionType'), [known, clean]);
  assert.deepEqual(arbitrationAveragePool([known, clean], runs, runs, 'filtered'), [known, clean]);
  const duration = arbitrationComparison(runs, runs)[0];
  assert.equal(duration.mean, 60);
  assert.equal(duration.cells[2].best, false);
});
