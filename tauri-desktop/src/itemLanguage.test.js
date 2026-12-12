import assert from 'node:assert/strict';
import test from 'node:test';
import { localizePlan, localizeRows, itemNames, saveLanguage, rewardLanguage, watchCatalog } from './itemLanguage.js';

test('un nouveau catalogue remplace les deux dictionnaires et prime sur le statut initial tardif', async () => {
  let publish, resolveStatus;
  const pending = new Promise(resolve => { resolveStatus = resolve; });
  const updates = [];
  const stop = watchCatalog(() => pending, async (_, listener) => { publish = listener; },
    (status, changed) => updates.push([status.etag, changed]));
  let version = 1;
  const names = (_, { language }) => language + version;
  const read = () => Promise.all(['de', 'en'].map(code => itemNames(names, code)));
  assert.deepEqual(await read(), ['de1', 'en1']);
  version++;
  publish({ payload: { etag: 'fresh' } });
  resolveStatus({ etag: 'old' });
  assert.deepEqual(await read(), ['de2', 'en2']);
  version++;
  publish({ payload: { etag: 'fresh', error: 'offline' } });
  assert.deepEqual(await read(), ['de2', 'en2']);
  stop();
  publish({ payload: { etag: 'late' } });
  assert.deepEqual(updates, [['fresh', true], ['fresh', false]]);
});

test('la priorité OCR suit les noms des objets et reste automatique hors français et anglais', () => {
  assert.equal(rewardLanguage('auto'), 'fr-FR');
  assert.equal(rewardLanguage('fr'), 'fr-FR');
  assert.equal(rewardLanguage('en'), 'en-US');
  assert.equal(rewardLanguage('de'), null);
});

test('la langue des objets conserve les identifiants de recette et les noms personnalisés', () => {
  const names = { '/product': 'Tellurium', '/other': 'Other' };
  const products = new Map([['/bp', '/product']]);
  const plan = { lines: [{ id: '/product', name: 'Tellure', owned: '0' }],
    subcrafts: [{ id: '/bp', name: 'Tellure', count: '1' }] };
  const localized = localizePlan(plan, names, products);
  assert.equal(localized.lines[0].name, 'Tellurium');
  assert.equal(localized.lines[0].owned, '0');
  assert.equal(localized.subcrafts[0].name, 'Tellurium');
  assert.equal(localized.subcrafts[0].id, '/bp');
  assert.equal(plan.lines[0].name, 'Tellure');
  const custom = { id: '/other', build: {}, name: 'Personnalisé' };
  assert.equal(localizeRows([custom], names)[0], custom);
});

test('un échec du catalogue laisse les noms existants et autorise une nouvelle tentative', async () => {
  let choice;
  const previous = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: {
    getItem: () => choice, setItem: (_, code) => { choice = code; },
  } });
  try {
    saveLanguage('en');
    assert.equal(await itemNames(() => { throw Error('indisponible'); }), null);
    const load = (_, { language }) => language;
    assert.equal(await itemNames(load), 'en');
    saveLanguage('auto');
    assert.equal(await itemNames(load), 'fr');
    assert.throws(() => saveLanguage('constructor'));
  } finally {
    if (previous) Object.defineProperty(globalThis, 'localStorage', previous);
    else delete globalThis.localStorage;
  }
});
