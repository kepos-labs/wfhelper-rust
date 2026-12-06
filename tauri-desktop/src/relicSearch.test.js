import assert from 'node:assert/strict';
import test from 'node:test';
import { matchesRelicSearch, relicSearchQuery, relicSearchTerms } from './relicSearch.js';

const relic = { name: 'Lith A10', counts: [1, 0, 0, 3], variants: [{ rewards: [
  { name: 'Épée Prime Blueprint' }, { name: 'Lame de Nikana Prime' },
] }, null, null, null] };
const terms = relicSearchTerms(relic);
const matches = (query, inventory = true) => matchesRelicSearch(relic, terms, relicSearchQuery(query), inventory);

test('matches compact codes, reordered words and accented text within the same reward', () => {
  assert.equal(matches('lith-a10'), true);
  assert.equal(matches('litha10'), true);
  assert.equal(matches('nikana lame'), true);
  assert.equal(matches('epee'), true);
  assert.equal(matches('nikana epee'), false);
});

test('refinement aliases filter owned stock and preserve the public catalog without stock', () => {
  assert.equal(matches('Lith A10 Éclatante radiant'), true);
  assert.equal(matches('Lith A10 flawless'), false);
  assert.equal(matches('Lith A10 impeccable', false), true);
  assert.equal(matches('impeccable intact'), true);
});

test('finds an unrefined relic by its reward without inventing refined copies', () => {
  const eterna = {
    name: 'Requiem Eterna',
    counts: [0, 0, 0, 0],
    variants: [null, null, null, null],
    unrefined: { rewards: [{ name: 'Lohk' }] },
  };
  const terms = relicSearchTerms(eterna);
  assert.equal(matchesRelicSearch(eterna, terms, relicSearchQuery('lohk'), true), true);
  assert.equal(matchesRelicSearch(eterna, terms, relicSearchQuery('lohk radiant'), true), false);
});
