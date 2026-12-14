import test from 'node:test';
import { quote } from './inventoryDisplay.js';
import assert from 'node:assert/strict';
import { dashboardValuation, inventoryValue, valuationLabel, nextPriceExpiry, setPartValue } from './inventoryValue.js';

const rows = [
  { id: 'exact-prime', quantity: 3n, group: 'parts' },
  { id: 'another-prime', quantity: 10n, group: 'parts' },
  { id: 'missing-price', quantity: 2n, group: 'parts' },
  { id: 'ranked-mod', quantity: 1n, group: 'mods' },
  { id: 'exact-prime', quantity: 3n, group: 'sets' },
  { id: 'exact-prime', quantity: 1n, group: 'equipment', build: { kind: 'Zaw' } },
  { id: 'unlisted-same-name', quantity: 60n, group: 'parts', name: 'Same' },
];
const now = 120_000;
const estimates = {
  'exact-prime': { prime_part: true, platinum: 17.5, ducats: 15, ttl_ms: 60_000 },
  'another-prime': { prime_part: true, platinum: 4, ducats: 25, ttl_ms: 60_000 },
  'missing-price': { prime_part: true, platinum: null, ducats: null, ttl_ms: 0 },
  'ranked-mod': { prime_part: false, platinum: 12, ducats: null, ttl_ms: 60_000 },
};

test('uses exact stack IDs, omits sets and built modular gear, and labels missing prices', () => {
  const view = inventoryValue(rows, estimates, 'prime', 5, now, now);
  assert.deepEqual(view, { platinum: 53n, ducats: 45n, counted: 2, platinumUnknown: 1, ducatsUnknown: 1 });
  assert.equal(inventoryValue(rows, estimates, 'tradable', 5, now, now).platinum, 65n);
  assert.equal(inventoryValue(rows, estimates, 'prime', 5, now, now + 60_000).platinumUnknown, 3);
});

test('scales and rounds a fractional estimate without rounding the stock first', () => {
  const id = 'exact-prime';
  const tally = inventoryValue([{ id, quantity: 9007199254740993n, group: 'parts' }],
    { [id]: { prime_part: true, platinum: 1.5, ducats: 15, ttl_ms: 1 } }, 'prime', 0, 0, 0);
  assert.equal(tally.platinum, 13510798882111490n);
  assert.equal(tally.ducats, 135107988821114895n);
});

test('owned mod ranks use their own sales, never a generic price or an expired rank', () => {
  const stock = [0, 3, 5, null].map(rank => ({ id: 'm', rank, quantity: rank === 0 ? 3n : 1n, group: 'mods' }));
  const items = { m: { platinum: 99, ttl_ms: 100, ranks: {
    0: { price: 4, ttl_ms: 80 }, 5: { price: 55, ttl_ms: 30 },
  } } };
  const total = (at, min = 0) => inventoryValue(stock, items, 'tradable', min, 0, at);
  assert.equal(total(1).platinum, 67n);
  assert.equal(total(1).platinumUnknown, 2);
  assert.equal(total(1, 5).platinum, 55n);
  assert.equal(total(30).platinum, 12n);
  assert.equal(total(30).platinumUnknown, 3);
});

test('dashboard values a raw mod pile and ranked copies without generic price leakage', () => {
  const id = '/Lotus/Upgrades/Mods/Warframe/AvatarAbilityDurationMod';
  const report = {
    items: { [id]: { platinum: 99, ttl_ms: 400 } },
    ranks: { [id]: { 0: { price: 3, ttl_ms: 100 }, 5: { price: 6, ttl_ms: 20 } } },
    stocks: [
      { category: 'RawUpgrades', id, quantity: '3' },
      { category: 'Upgrades', id, quantity: '2' },
    ],
    mod_ranks: {
      RawUpgrades: { [id]: { unranked: '3', unknown: '0', ranks: [] } },
      Upgrades: { [id]: { unranked: '0', unknown: '0', ranks: [
        { rank: 5, quantity: '1' }, { rank: 1, quantity: '1' },
      ] } },
    },
  };
  const { items, stocks } = dashboardValuation(report, 10);
  const value = at => inventoryValue(stocks, items, 'tradable', 0, 10, at);
  assert.equal(value(10).platinum, 15n);
  assert.equal(value(10).platinumUnknown, 1);
  assert.equal(nextPriceExpiry(items, 10, 10), 30);
  assert.equal(value(30).platinum, 9n);
  assert.equal(value(30).platinumUnknown, 2);
});

test('arcane ranks use only physical copies even when another rank has a valid quote', () => {
  const id = '/Lotus/Upgrades/CosmeticEnhancers/Defensive/GolemArcaneShieldRegenOnDamage';
  const { items, stocks } = dashboardValuation({
    items: { [id]: { platinum: 200, max_rank: 5, ttl_ms: 500 } },
    ranks: { [id]: { 0: { price: 3, ttl_ms: 60 }, 5: { price: 75, ttl_ms: 60 } } },
    stocks: [
      { category: 'RawUpgrades', id, quantity: '2' },
      { category: 'Arcanes', id, quantity: '3' },
    ],
    mod_ranks: {
      RawUpgrades: { [id]: { unranked: '2', unknown: '0', ranks: [] } },
      Arcanes: { [id]: { unranked: '0', unknown: '1', ranks: [
        { rank: 5, quantity: '1' }, { rank: 6, quantity: '1' },
      ] } },
    },
  }, 0);
  assert.deepEqual(stocks.map(row => [row.group, row.rank, row.quantity]), [
    ['arcanes', 0, 2n], ['arcanes', 5, 1n], ['arcanes', null, 2n],
  ]);
  assert.equal(inventoryValue(stocks, items, 'tradable', 0, 0, 0).platinum, 81n);
  const filtered = inventoryValue(stocks.filter(row => row.rank > 0), items, 'tradable', 0, 0, 0);
  assert.equal(filtered.platinum, 75n);
  assert.equal(filtered.counted, 1);
});

test('complete set, consumed parts and crafted equipment do not share a valuation', () => {
  const set = { id: 's', group: 'sets', quantity: 2n, parts: [
    { id: 'handle', required: '2', owned: '5' }, { id: 'blade', required: '1', owned: '2' },
  ] };
  const equipped = { id: 's', group: 'equipment', quantity: 1n };
  const report = { received: 10, items: {
    'set:s': { platinum: 17, ttl_ms: 20 },
    handle: { platinum: 3, ttl_ms: 10 }, blade: { platinum: 6, ttl_ms: 20 },
  } };
  assert.equal(quote(set, report, 10, 'platinum'), 17);
  assert.equal(quote(equipped, report, 10, 'platinum'), null);
  assert.equal(setPartValue(set, report, 10), 12);
  assert.equal(setPartValue(set, report, 20), null);
  const parts = set.parts.map(p => ({ ...p, quantity: BigInt(p.owned), group: 'parts' }));
  assert.equal(inventoryValue([set, equipped, ...parts], report.items, 'tradable', 0, 10, 10).platinum, 27n);
  assert.equal(quote(set, { received: 10, items: { s: { platinum: 8, ttl_ms: 30 } } }, 10, 'platinum'), null);
});

test('a fully expired stock cannot be displayed as zero platinum', () => {
  const totals = at => inventoryValue(rows, estimates, 'prime', 5, now, at);
  assert.equal(valuationLabel(totals(now), 'platinum'), 'Au moins 53');
  assert.equal(valuationLabel(totals(now + 60000), 'platinum'), 'Inconnu');
  assert.equal(valuationLabel({ counted: 1, ducats: 0n, ducatsUnknown: 0 }, 'ducats'), '0');
});
