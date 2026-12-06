import { deepEqual, equal, throws } from 'node:assert/strict';
import test from 'node:test';
import { mergeProfileScans, parseProfileScans, selectCodexRows } from './masteryCodex.js';

const row = (id, name, faction = 'corpus', scans = null, required = 20) =>
  ({ id: '/Lotus/' + id, name, faction, scans, required, planets: [] });

test('accepts both upstream profile layouts, retaining only validated scan counts', () => {
  const raw = [{ type: '/Lotus/Foo', scans: 0 }, { type: '/Lotus/Foo', scans: 3 },
    { type: '/Lotus/Safe', scans: 0 }, { type: '/Lotus/Invalid', scans: '99' }];
  for (const profile of [{ Stats: { Scans: raw } }, { Results: [{ Stats: { Scans: raw } }] }]) {
    deepEqual([...parseProfileScans(profile)], [['/Lotus/Foo', 3], ['/Lotus/Safe', 0]]);
  }
  throws(() => parseProfileScans({ MiscItems: [] }));
});

test('joins unique profile aliases without merging Eximus or local fragments from another source', () => {
  const rows = [
    row('FooAgent', 'Foo'), row('FooAgentLeader', 'Foo Eximus'),
    row('Fragment', 'Local fragment', 'lore', 4),
    row('A/SharedAgent', 'Shared A'), row('B/SharedAgent', 'Shared B'),
    row('UnseenAgent', 'Unseen'),
  ];
  const profile = new Map([
    ['/Lotus/Avatars/FooAvatar', 12], ['/Lotus/Avatars/FooAvatarLeader', 2],
    ['/Lotus/SharedAvatar', 8],
  ]);
  const merged = mergeProfileScans(rows, profile);
  equal(merged.find(row => row.name === 'Foo').scans, 12);
  equal(merged.find(row => row.name === 'Foo Eximus').scans, 2);
  equal(merged.find(row => row.name === 'Local fragment').scans, null);
  equal(merged.find(row => row.name === 'Unseen').scans, 0);
  equal(merged.find(row => row.name === 'Shared A').scans, null);
  equal(merged.find(row => row.id === '/Lotus/SharedAvatar').scans, 8);
});

test('progress sorting puts unknown and unquantified rows last and incomplete excludes both', () => {
  const rows = [row('A', 'A', 'corpus'), row('B', 'B', 'corpus', 5, null),
    row('C', 'C', 'corpus', 13), row('D', 'D', 'corpus', 2, 3), row('E', 'E', 'corpus', 25)];
  deepEqual(selectCodexRows(rows, { sort: 'progress' }).map(row => row.name), ['E', 'D', 'C', 'A', 'B']);
  deepEqual(selectCodexRows(rows, { incomplete: true, sort: 'scans' }).map(row => row.name), ['C', 'D']);
});
