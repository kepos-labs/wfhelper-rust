import { deepEqual, equal } from 'node:assert/strict';
import test from 'node:test';
import { estimateMasteryPlatinum, rankMasteryPlatinum, selectMasteryQuoteIds } from './masteryPlatinum.js';

const row = { id: '/Lotus/Set', name: 'Set', xp: 6000, parts: [
  { id: '/Lotus/A', missing: 2 }, { id: '/Lotus/B', missing: 1 },
] };

test('all missing pieces must have a positive exact quote before comparing a full set', () => {
  const quotes = new Map([['/Lotus/A', 7], ['/Lotus/Set', 20], ['/Lotus/BPrime', 2]]);
  equal(estimateMasteryPlatinum(row, quotes), null);
  quotes.set('/Lotus/B', 0);
  equal(estimateMasteryPlatinum(row, quotes), null);
  quotes.set('/Lotus/B', 8);
  deepEqual(estimateMasteryPlatinum(row, quotes), { cost: 20, partsCost: 22, setPrice: 20, purchase: 'set' });
  quotes.set('/Lotus/Set', 30);
  deepEqual(estimateMasteryPlatinum(row, quotes), { cost: 22, partsCost: 22, setPrice: 30, purchase: 'parts' });
});

test('a set quote cannot cover a missing non-tradable resource or earn XP per platinum', () => {
  const quotes = new Map([['/Lotus/A', 7], ['/Lotus/B', 8], ['/Lotus/Set', 20]]);
  const [blocked] = rankMasteryPlatinum([{ ...row, resources: [{ id: '/Lotus/Cell', missing: 1 }] }], quotes);
  equal(blocked.estimate, null);
  equal(blocked.efficiency, null);
  equal(estimateMasteryPlatinum({ ...row, resources: [] }, quotes).cost, 20);
});

test('a set only replaces its own parts, never the two prerequisite weapons', () => {
  const pair = { id: 'pair', parts: [
    { id: 'link', missing: 1 }, { id: 'single', missing: 2, outside_set: true },
  ] };
  const prices = new Map([['pair', 8], ['link', 3], ['single', 8]]);
  equal(estimateMasteryPlatinum(pair, prices).cost, 19);
  prices.set('link', 12);
  equal(estimateMasteryPlatinum(pair, prices).cost, 24);
  const onlyWeapons = { ...pair, parts: pair.parts.slice(1) };
  equal(estimateMasteryPlatinum(onlyWeapons, prices).cost, 16);
  deepEqual(selectMasteryQuoteIds([onlyWeapons], new Map()), ['single']);
  prices.delete('single');
  equal(estimateMasteryPlatinum(pair, prices), null);
});

test('request deduplication never splits one item and respects the backend quote cap', () => {
  const second = { id: '/Lotus/Set2', parts: [{ id: '/Lotus/A' }, { id: '/Lotus/C' }] };
  deepEqual(selectMasteryQuoteIds([row, second], new Map(), 4), ['/Lotus/A', '/Lotus/B', '/Lotus/Set']);
  deepEqual(selectMasteryQuoteIds([row, second], new Map([['/Lotus/A', 7], ['/Lotus/B', null]]), 4),
    ['/Lotus/Set', '/Lotus/C', '/Lotus/Set2']);
});

test('market route ranking picks highest verified XP per platinum and preserves unpriced rows', () => {
  const ids = ['C', 'D', 'E'];
  const rows = ids.map((name, i) => ({ id: '/Lotus/' + name, name, xp: [500, 3000, 9000][i], parts: [{ id: '/Lotus/' + name + 'Part', missing: 1 }] }));
  const quotes = new Map([['/Lotus/CPart', 2], ['/Lotus/DPart', 3]]);
  deepEqual(rankMasteryPlatinum(rows, quotes, 'efficiency').map(r => r.name), ['D', 'C', 'E']);
  deepEqual(rankMasteryPlatinum(rows, quotes, 'cost').map(r => r.name), ['C', 'D', 'E']);
  equal(rankMasteryPlatinum(rows, quotes, 'efficiency').at(-1).estimate, null);
});

test('whole equipment is priced by its exact item rather than as an incomplete set', () => {
  const hek = '/Lotus/Weapons/Syndicates/SteelMeridian/LongGuns/SMHek';
  const direct = { id: hek, name: 'Vaykor Hek', xp: 3000, parts: [], direct: true };
  const quotes = new Map([['/Lotus/Weapons/Tenno/Shotgun/Hek', 10]]);
  equal(estimateMasteryPlatinum(direct, quotes), null);
  deepEqual(selectMasteryQuoteIds([direct], quotes), [hek]);
  quotes.set(hek, 36);
  equal(estimateMasteryPlatinum(direct, quotes)?.purchase, 'equipment');
  equal(estimateMasteryPlatinum(direct, quotes)?.cost, 36);
  equal(estimateMasteryPlatinum({ ...direct, direct: false }, quotes), null);
});
