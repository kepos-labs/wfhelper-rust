import assert from 'node:assert/strict';
import test from 'node:test';
import { AYATAN_SCULPTURES, ayatanSculptureEndo, ayatanStarsOf } from '../../config/shared/ayatanEndo.ts';
import { ayatanListingValue, ayatanSculpture } from './ayatanMarket.js';

test('public Ayatan cards agree with the upstream catalogue for every socket configuration', () => {
  for (const source of AYATAN_SCULPTURES) {
    const sculpture = ayatanSculpture(source.slug);
    assert.ok(sculpture, source.slug);
    for (let amber = 0; amber <= source.maxAmberStars; amber++) {
      for (let cyan = 0; cyan <= source.maxCyanStars; cyan++) {
        const upstream = ayatanSculptureEndo(source, ayatanStarsOf(source, { amberStars: amber, cyanStars: cyan }));
        const listing = { amber_stars: amber, cyan_stars: cyan, platinum: 20, per_trade: 2 };
        assert.deepEqual(ayatanListingValue(sculpture, listing), {
          stars: { amber, cyan }, endo: upstream, endoPerPlatinum: upstream / 10
        });
      }
    }
  }
  assert.equal(ayatanSculpture('ayatan_amber_star'), null);
});

test('absent socket fields use the empty sculpture and a zero price has no ratio', () => {
  assert.deepEqual(ayatanListingValue(ayatanSculpture('ayatan_anasa_sculpture'), {
    platinum: 0, per_trade: 1
  }), { stars: { amber: 0, cyan: 0 }, endo: 2000, endoPerPlatinum: null });
});
