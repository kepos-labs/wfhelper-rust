import { deepEqual, equal } from 'node:assert/strict';
import test from 'node:test';
import { incarnonStatus, incarnonSummary, validIncarnonFilter, paginateIncarnonGroups } from './masteryIncarnon.js';

test('missing means a known weapon family with no upgrade or adapter', () => {
  const rows = [
    { kind: 'Genesis', owned: true, unlocked: false, adapters: '0' },
    { kind: 'Genesis', owned: null, unlocked: false, adapters: '2' },
    { kind: 'Genesis', owned: true, unlocked: true, adapters: '2' },
    { kind: 'Natif', owned: false, unlocked: false, adapters: '0', blueprint: true },
    { kind: 'Natif', owned: null, unlocked: false, adapters: '0' },
    { kind: 'Type inconnu', owned: true, unlocked: false, adapters: '0' },
  ];
  deepEqual(rows.map(incarnonStatus), ['missing', 'adapter', 'unlocked', 'missing', 'unknown', 'unknown']);
  deepEqual(incarnonSummary(rows), { unlocked: 1, total: 5, unknown: 1 });
});

test('persisted Incarnon selection accepts only current filter keys', () => {
  equal(validIncarnonFilter('missing'), 'missing');
  equal(validIncarnonFilter('upcoming'), 'upcoming');
  equal(validIncarnonFilter('stale-key'), 'all');
  equal(validIncarnonFilter(null), 'all');
});

test('more than one page of Genesis rows never hides native and unknown groups', () => {
  const rows = [
    ...Array.from({ length: 45 }, (_, i) => ({ kind: 'Genesis', id: 'g' + i })),
    { kind: 'Natif', id: 'n1' }, { kind: 'Type inconnu', id: 'u1' },
  ];
  const groups = [{ key: 'Genesis' }, { key: 'Natif' }, { key: 'Type inconnu' }];
  const pages = paginateIncarnonGroups(rows, groups, 40);
  deepEqual(pages.map(page => [page.key, page.rows.length, page.total]), [
    ['Genesis', 40, 45], ['Natif', 1, 1], ['Type inconnu', 1, 1],
  ]);
});
