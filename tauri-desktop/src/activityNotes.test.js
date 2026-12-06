import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { activityNoteKey, readActivityNote, saveActivityNote } from './activityNotes.js';

const row = { id: '2026-02-01_06-25-37-2', date: 1769927137123, truncated: true };

test('a truncated run keeps its note on re-import, with no cross-kind or cross-date collision', () => {
  const entries = new Map();
  const open = () => ({
    localStorage: {
      getItem: key => entries.get(key),
      setItem: (key, text) => entries.set(key, text),
      removeItem: key => entries.delete(key),
    },
  });
  const key = activityNoteKey('arbitrations', row);
  assert.ok(key);
  assert.equal(saveActivityNote(key, '  Pylône à revoir\nPrendre un autre mod.  ', open()),
    'Pylône à revoir\nPrendre un autre mod.');
  assert.equal(readActivityNote(activityNoteKey('arbitrations', { ...row, truncated: false, drones: 4 }), open()),
    'Pylône à revoir\nPrendre un autre mod.');
  assert.equal(readActivityNote(activityNoteKey('profit-taker', row), open()), '');
  assert.equal(readActivityNote(activityNoteKey('arbitrations', { ...row, date: row.date + 1 }), open()), '');
  assert.equal(saveActivityNote(key, ' ', open()), '');
  assert.equal(readActivityNote(key, open()), '');
  assert.equal(entries.size, 0);
});

test('missing or non-production IDs cannot be used to bind notes to a different session', () => {
  for (const id of ['', 'constructor', null, 'arbi', '../2026-02-01_06-25-37']) {
    assert.equal(activityNoteKey('arbitrations', { ...row, id }), null);
  }
  assert.equal(activityNoteKey('arbitrations', { ...row, date: null }), null);
  assert.equal(activityNoteKey('missions', row), null);
});
