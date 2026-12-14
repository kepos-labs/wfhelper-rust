import { deepEqual, equal } from 'node:assert/strict';
import test from 'node:test';
import { mergeProfileScans, selectCodexRows } from './masteryCodex.js';

const row = (id, name, faction = 'corpus', scans = null, required = 20) =>
  ({ id: '/Lotus/' + id, name, faction, scans, required, planets: [] });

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
  equal(merged.find(row => row.name === 'Local fragment').scans, 0);
  equal(merged.find(row => row.name === 'Unseen').scans, 0);
  equal(merged.find(row => row.name === 'Shared A').scans, null);
  equal(merged.find(row => row.id === '/Lotus/SharedAvatar').scans, 8);
});

test('a loaded profile includes unreported fragments in incomplete results while an absent profile preserves uncertainty', () => {
  const rows = [
    row('CorpusReliefG', 'A New Beginning', 'lore', null, 1),
    row('Aftermath', 'The Aftermath', 'lore', null, 6),
    row('Unknown', 'Unknown threshold', 'lore', null, null),
  ];
  const options = { faction: 'lore', filter: 'incomplete' };
  deepEqual(selectCodexRows(mergeProfileScans(rows, null), options), []);
  const merged = mergeProfileScans(rows, new Map([['/Lotus/Aftermath', 1]]));
  deepEqual(selectCodexRows(merged, options).map(item => [item.id, item.scans]), [
    ['/Lotus/CorpusReliefG', 0], ['/Lotus/Aftermath', 1],
  ]);
});

test('progress sorting puts unknown and unquantified rows last and incomplete excludes both', () => {
  const rows = [row('A', 'A', 'corpus'), row('B', 'B', 'corpus', 5, null),
    row('C', 'C', 'corpus', 13), row('D', 'D', 'corpus', 2, 3), row('E', 'E', 'corpus', 25)];
  deepEqual(selectCodexRows(rows, { sort: 'progress' }).map(row => row.name), ['E', 'D', 'C', 'A', 'B']);
  deepEqual(selectCodexRows(rows, { incomplete: true, sort: 'scans' }).map(row => row.name), ['C', 'D']);
});

test('a known Eximus takes either canonical or legacy avatar scans without crediting its base enemy', () => {
  const rows = [row('RifleLancerAgent', 'Lancer'),
    row('RifleLancerAgent#leader', 'Lancer Eximus', 'corpus', null, 3)];
  const profile = new Map([
    ['/Lotus/RifleLancerAgent#leader', 2],
    ['/Lotus/Avatars/RifleLancerLeaderAvatar', 3],
  ]);
  const merged = mergeProfileScans(rows, profile);
  equal(merged.length, 2);
  deepEqual(merged.map(item => [item.name, item.scans, item.required]), [
    ['Lancer', 0, 20], ['Lancer Eximus', 3, 3],
  ]);
});
