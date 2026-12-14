import assert from 'node:assert/strict';
import test from 'node:test';
import { matchesRelicSearch, relicSearchQuery, relicSearchTerms } from './relicSearch.js';
import { localizeRelics } from './itemLanguage.js';

test('les récompenses traduites gardent les quantités, la clé de prix et la recherche canonique', () => {
  const key = '/Lotus/Types/Recipes/Components/FormaBlueprint';
  const drop = { item_id: key, name: '2X Forma Blueprint', chance: 11, ducats: 0 };
  const original = { ...relic, variants: [null, { rewards: [drop] }], unrefined: { rewards: [drop] } };
  const [translated] = localizeRelics([original], { [key]: 'Plano de Forma' });
  for (const variant of [translated.variants[1], translated.unrefined]) {
    assert.deepEqual(variant.rewards[0], { ...drop, displayName: '2X Plano de Forma' });
  }
  for (const query of ['plano', 'blueprint', '2X Forma']) {
    assert(matchesRelicSearch(translated, relicSearchTerms(translated), relicSearchQuery(query), false));
  }
  assert.equal(drop.displayName, undefined);
});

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
