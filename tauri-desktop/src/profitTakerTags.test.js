import assert from 'node:assert/strict';
import test from 'node:test';
import { cleanProfitTakerTags, matchesProfitTakerTag, profitTakerTagStorageKey, readProfitTakerTags, writeProfitTakerTags } from './profitTakerTags.js';

const row = { id: '2026-03-01_23-00-00', date: 1_772_400_000_000 };

test('les étiquettes des deux modes restent séparées à identifiant égal', () => {
  const key = profitTakerTagStorageKey(row, 'arbitrations');
  assert.ok(key);
  assert.notEqual(key, profitTakerTagStorageKey(row));
});

test('same persisted identity survives reimport while separate dates and notes stay isolated', () => {
  const slots = new Map();
  const browser = { localStorage: {
    getItem: key => slots.get(key) ?? null, setItem: (key, value) => slots.set(key, value), removeItem: key => slots.delete(key),
  }};
  const key = profitTakerTagStorageKey(row);
  assert.notEqual(key, profitTakerTagStorageKey({ ...row, date: row.date + 1 }));
  assert.ok(key.includes('activity-tags'));
  assert.equal(readProfitTakerTags(key, browser), null);
  writeProfitTakerTags(key, [' Calme  ici ', 'CALME ICI', 'Régulier'], browser);
  const reopened = readProfitTakerTags(profitTakerTagStorageKey({ ...row }), browser);
  assert.deepEqual(reopened, ['Calme ici', 'Régulier']);
  assert.equal(matchesProfitTakerTag(reopened, ' CALME ICI '), true);
  assert.equal(matchesProfitTakerTag(reopened, 'calme'), false);
  writeProfitTakerTags(key, [], browser);
  assert.deepEqual(readProfitTakerTags(key, browser), []);
  writeProfitTakerTags(key, null, browser);
  assert.equal(readProfitTakerTags(key, browser), null);
});

test('labels stay bounded and corrupt local storage is surfaced without rewriting', () => {
  const tags = cleanProfitTakerTags(['a'.repeat(50), '\u0001', ...Array.from({ length: 20 }, (_, i) => String(i))]);
  assert.equal(tags[0].length, 32);
  assert.equal(tags.length, 12);
  assert.equal(profitTakerTagStorageKey({ ...row, id: 'untrusted' }), null);
  const browser = { localStorage: { getItem: () => '{}', setItem: () => assert.fail('Unexpected write') } };
  assert.throws(() => readProfitTakerTags(profitTakerTagStorageKey(row), browser), /illisibles/);
});
