import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { averagePrice, fifoCostBasis, summarizeTradeItems } from './tradeItems.js';

const item = (internalName, direction, quantity, name = 'Objet') => ({ internalName, direction, quantity, name });
const trade = (kind, platinum, items, itemsIncomplete = false) => ({ kind, platinum, items, itemsIncomplete });

test('FIFO uses the oldest cost and keeps the uncovered sale separate', () => {
  const purchase = (date, amount, quantity) => ({ date, ...trade('Achat', amount, [item('/a', 'Reçu', quantity)]) });
  const sale = (date, amount, quantity) => ({ date, ...trade('Vente', amount, [item('/a', 'Donné', quantity)]) });
  const result = fifoCostBasis([sale(3, '90', '3'), purchase(2, '30', '1'), purchase(1, '10', '1'), sale(4, '20', '1')]);
  assert.deepEqual(result, { sold: 4n, matched: 2n, unknown: 2n, revenue: 6000n, cost: 4000n, margin: 2000n });
  assert.equal(fifoCostBasis([sale(1, '20', '1'), purchase(2, '0', '1')]).margin, null);
  assert.equal(fifoCostBasis([purchase(1, '0', '1'), sale(2, '0', '1')]).margin, 0n);
});

test('FIFO respects ISO instants from Tauri and buys first only on a timestamp tie', () => {
  const sale = { date: '2026-12-10T12:00:00Z', ...trade('Vente', '30', [item('/a', 'Donné', '1')]) };
  const later = { date: '2026-12-10T11:30:00-01:00', ...trade('Achat', '9', [item('/a', 'Reçu', '1')]) };
  assert.equal(fifoCostBasis([later, sale]).margin, null);
  const simultaneous = { ...later, date: '2026-12-10T13:00:00+01:00', platinum: '12' };
  assert.equal(fifoCostBasis([later, sale, simultaneous]).margin, 1800n);
});

test('FIFO consumes outgoing swaps and does not infer a price for mixed lots', () => {
  const result = fifoCostBasis([
    { date: 1, ...trade('Achat', '40', [item('/a', 'Reçu', '1'), item('/b', 'Reçu', '1')]) },
    { date: 2, ...trade('Achat', '3', [item('/a', 'Reçu', '2')]) },
    { date: 3, ...trade('Échange', '0', [item('/a', 'Donné', '1')]) },
    { date: 4, ...trade('Vente', '6', [item('/a', 'Donné', '2')]) },
  ]);
  assert.deepEqual(result, { sold: 2n, matched: 2n, unknown: 0n, revenue: 600n, cost: 300n, margin: 300n });
});

test('FIFO allocates every cent across partial sales without losing large integer amounts', () => {
  const result = fifoCostBasis([
    { date: 1, ...trade('Achat', '9007199254740993', [item('/a', 'Reçu', '7')]) },
    ...Array.from({ length: 7 }, (_, index) => ({
      date: index + 2, ...trade('Vente', '0', [item('/a', 'Donné', '1')]),
    })),
  ]);
  assert.equal(result.cost, 900719925474099300n);
  assert.equal(result.margin, -900719925474099300n);
});

test('only an unambiguous single-item transaction contributes to realized prices', () => {
  const rows = [
    trade('Vente', '9007199254740993', [item('/a', 'Donné', '2'), item('/a', 'Donné', '1')]),
    trade('Vente', '60', [item('/a', 'Donné', '3'), item('/b', 'Donné', '1')]),
    trade('Vente', '35', [item('/a', 'Donné', '1'), item('/b', 'Reçu', '2')]),
    trade('Achat', '40', [item('/a', 'Reçu', '2')], true),
    trade('Achat', '20', [item('/a', 'Reçu', '3')]),
    trade('Échange', '0', [item('/a', 'Donné', '5'), item('/b', 'Reçu', '1')]),
    trade('Vente', '15', [item(null, 'Donné', '1')]),
  ];
  const result = summarizeTradeItems(rows);
  assert.equal(result.items.length, 2, 'identical labels with distinct IDs never merge');
  const [a, b] = result.items;
  assert.deepEqual([a.sold, a.bought, a.swappedOut], [7n, 5n, 5n]);
  assert.deepEqual([a.received, a.pricedSold, a.spent, a.pricedBought], [9007199254740993n, 3n, 20n, 3n]);
  assert.deepEqual([b.sold, b.swappedIn, b.other, b.received], [1n, 1n, 2n, null]);
  assert.equal(result.unallocated, 150n);
  assert.equal(result.unidentified, 1n);
  assert.deepEqual(averagePrice(a.received, a.pricedSold), [3002399751580331n, '00']);
  assert.deepEqual(averagePrice(a.spent, a.pricedBought), [6n, '67']);
});

test('same identifier at distinct observed ranks does not collapse into one priced lot', () => {
  const result = summarizeTradeItems([
    trade('Vente', '10', [item('/a', 'Donné', '1', 'Arcane (Rank 1)'), item('/a', 'Donné', '2', 'Arcane (Rank 5)')]),
    trade('Vente', '50', [item('/generic-riven', 'Donné', '1', 'Paris Visi-toxican (Riven Rank 5)')]),
  ]);
  assert.equal(result.items.length, 2);
  assert.equal(result.unallocated, 60n);
  assert.equal(result.unidentified, 1n);
  assert.ok(result.items.every(item => item.received === null));
});
