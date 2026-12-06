import { deepEqual, equal } from 'node:assert/strict';
import test from 'node:test';
import { watchMasteryInventory } from './masteryInventoryWatch.js';

test('only reprojects when an inventory revision or its validity changes', async () => {
  let snapshot = { source_revision: 'first', warning: null };
  let probe = { revision: 'first', state: 'ready' };
  const refreshed = [];
  const watch = watchMasteryInventory({
    snapshot: () => snapshot,
    busy: () => false,
    probe: async () => probe,
    refresh: async () => {
      refreshed.push(probe);
      snapshot = { source_revision: probe.revision, warning: probe.state === 'previous' ? 'partial write' : null };
    },
  });
  await watch.poll();
  await watch.poll();
  equal(refreshed.length, 0);

  probe = { revision: 'first', state: 'previous' };
  await watch.poll();
  await watch.poll();
  probe = { revision: 'first', state: 'ready' };
  await watch.poll();
  probe = { revision: 'second', state: 'ready' };
  await watch.poll();
  deepEqual(refreshed.map(({revision, state}) => [revision, state]), [
    ['first', 'previous'], ['first', 'ready'], ['second', 'ready'],
  ]);
});

test('suppresses duplicate probes and discards a pending probe after manual refresh or disposal', async () => {
  let snapshot = { source_revision: 'old', warning: null };
  let probes = 0;
  let refreshed = 0;
  let finishProbe;
  const watch = watchMasteryInventory({
    snapshot: () => snapshot,
    busy: () => false,
    probe: () => {
      probes++;
      return new Promise(resolve => { finishProbe = resolve; });
    },
    refresh: async () => { refreshed++; },
  });
  const old = watch.poll();
  await watch.poll();
  equal(probes, 1);
  snapshot = { source_revision: 'current', warning: null };
  finishProbe({ revision: 'intermediate', state: 'ready' });
  await old;
  equal(refreshed, 0);

  const stopped = watch.poll();
  watch.stop();
  finishProbe({ revision: 'next', state: 'ready' });
  await stopped;
  equal(refreshed, 0);
  await watch.poll();
  equal(probes, 2);
});

test('recovers a failed initial load when the source becomes available', async () => {
  let probe = { revision: null, state: 'unavailable' };
  let refreshed = 0;
  const watch = watchMasteryInventory({
    snapshot: () => null,
    busy: () => false,
    probe: async () => probe,
    refresh: async () => { refreshed++; },
  });
  await watch.poll();
  equal(refreshed, 0);
  probe = { revision: 'available', state: 'ready' };
  await watch.poll();
  equal(refreshed, 1);
});
