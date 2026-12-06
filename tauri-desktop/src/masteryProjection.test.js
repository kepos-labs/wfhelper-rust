import { deepEqual, equal } from 'node:assert/strict';
import test from 'node:test';
import { masteryProjection, sumMasteryXp } from './masteryProjection.js';

test('banked tests remain visible without any further known XP', () => {
  deepEqual(masteryProjection({ rank: 29, banked_rank: 31 }, null),
    { banked: 31, pending: 2, projected: null });
});

test('already-banked ranks are not attributed to the plan', () => {
  const account = { rank: 29, banked_rank: 30 };
  equal(masteryProjection(account, 30).projected, null);
  equal(masteryProjection(account, 31).projected, 31);
  deepEqual(masteryProjection({ rank: 31, banked_rank: 31 }, 31),
    { banked: 31, pending: 0, projected: null });
});

test('unknown gains stay distinct and unavailable or imprecise totals give no estimate', () => {
  deepEqual(sumMasteryXp([6000, null, 0, -2, Infinity]), { known: 6000, unknown: 3 });
  equal(masteryProjection({ rank: 7 }, 8), null);
  equal(masteryProjection({ rank: 7, banked_rank: 7 }, 8, false), null);
  deepEqual(masteryProjection({ rank: 7, banked_rank: 7 }, 8), { banked: 7, pending: 0, projected: 8 });
  equal(masteryProjection({ rank: 7, banked_rank: Number.MAX_SAFE_INTEGER + 2 }, 8), null);
});
