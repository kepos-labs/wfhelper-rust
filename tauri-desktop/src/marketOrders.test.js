import test from 'node:test';
import assert from 'node:assert/strict';
import { marketWhisper, rankedOffers } from './marketOrders.js';

test('les offres du mod restent au rang choisi même sans vendeur, y compris au rang zéro', () => {
  const offer = (rank, platinum, per_trade = 1, status = 'ingame') =>
    ({ player: 'Vendeur', rank, platinum, per_trade, status });
  const sell = [offer(0, 7), offer(3, 16), offer(3, 30, 2, 'online'), offer(3, 8, 1, 'offline'), offer(10, 21)];
  const view = rank => rankedOffers({ sell }, 'sell', rank, true, 'best');
  assert.deepEqual(view(3), [sell[2], sell[1]]);
  assert.deepEqual(view(4), []);
  assert.deepEqual(view(0), [sell[0]]);
  assert.match(marketWhisper('Dentelure', 'sell', view(0)[0]), /rang 0 pour 7 platines/);
  assert.match(marketWhisper('Dentelure', 'sell', view(3)[0]), /2 × Dentelure · rang 3 pour 30 platines/);
});
