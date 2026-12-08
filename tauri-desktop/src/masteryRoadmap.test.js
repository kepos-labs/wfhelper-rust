import { deepEqual, equal } from 'node:assert/strict';
import test from 'node:test';
import { roadmapCategories, roadmapRankRequirement, selectRoadmap, summarizeRoadmapRoute, validRoadmapMode } from './masteryRoadmap.js';

test('roadmap filters before ranking and preserves the recommended order until XP is selected', () => {
  const equipment = new Map([
    ['/owned', { category: 'Warframes', remaining_xp: 5300 }],
    ['/weapon', { category: 'Armes', remaining_xp: 9000 }],
  ]);
  const rows = [
    { id: '/future', name: 'Futur', category: 'Warframes', xp: null },
    { id: '/plan', name: 'Plan', category: 'Warframes', xp: 3000 },
    { id: '/weapon', name: 'Arme' },
    { id: '/owned', name: 'Possédé' },
  ];
  const recommendations = selectRoadmap(rows, equipment, 'Warframes', 'recommended');
  deepEqual(recommendations.map(item => item.id), ['/future', '/plan', '/owned']);
  const ranked = selectRoadmap(rows, equipment, 'Warframes', 'xp');
  deepEqual(ranked.map(item => [item.id, item.xp ?? null]), [
    ['/owned', 5300], ['/plan', 3000], ['/future', null],
  ]);
  equal(rows[0].id, '/future');
  equal(validRoadmapMode('relics'), 'relics');
  equal(validRoadmapMode('retired'), 'easy');
});

test('a roadmap rank lock uses the earned rank and preserves unknown requirements', () => {
  deepEqual(roadmapRankRequirement(12, 8), { rank: 12, locked: true });
  deepEqual(roadmapRankRequirement(12, 12), { rank: 12, locked: false });
  deepEqual(roadmapRankRequirement(12, null), { rank: 12, locked: false });
  equal(roadmapRankRequirement(0, 0), null);
  equal(roadmapRankRequirement(null, 10), null);
});

test('roadmap shares the category list across loaded routes, including an active category with no current matches', () => {
  const collection = new Map([['/easy', { category: 'Principales' }]]);
  const easy = [{ id: '/easy' }];
  const relics = [{ id: '/relic', category: 'Mêlée' }, { id: '/unknown' }];
  const platinum = [{ id: '/trade', category: 'Mêlée' }];
  deepEqual(roadmapCategories(collection, 'Warframes', easy, relics, platinum), ['Mêlée', 'Principales', 'Warframes']);
  deepEqual(roadmapCategories(collection, '', easy, null, null), ['Principales']);
});

test('roadmap totals distinguish unloaded routes, unknown XP, and incomplete prices', () => {
  equal(summarizeRoadmapRoute(null), null);
  deepEqual(summarizeRoadmapRoute([]), { total: 0, known: 0, unknown: 0 });
  const rows = [
    { id: 'quoted', xp: 3000, estimate: { cost: 10 } },
    { id: 'unpriced', xp: 6000, estimate: null },
    { id: 'unknown-xp', xp: null, estimate: { cost: 15 } },
  ];
  deepEqual(summarizeRoadmapRoute(rows), { total: 3, known: 9000, unknown: 1 });
  deepEqual(summarizeRoadmapRoute(rows, item => item.estimate != null), { total: 2, known: 3000, unknown: 1 });
});
