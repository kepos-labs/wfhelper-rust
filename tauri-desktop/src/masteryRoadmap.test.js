import { deepEqual, equal } from 'node:assert/strict';
import test from 'node:test';
import { selectRoadmap, validRoadmapMode } from './masteryRoadmap.js';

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
