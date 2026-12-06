import test from 'node:test';
import assert from 'node:assert/strict';
import { detachedWorldPanel, WORLD_DETACHED_PANELS } from './worldDetached.js';

test('only the exact native window label can activate a known detached panel route', () => {
  for (const [id, panel] of Object.entries(WORLD_DETACHED_PANELS)) {
    assert.deepEqual(detachedWorldPanel('?world-panel=' + id, 'world-' + id), { id, ...panel });
    assert.equal(detachedWorldPanel('?world-panel=' + id, 'main'), null);
    assert.equal(detachedWorldPanel('?world-panel=' + id + '&world-panel=' + id, 'world-' + id), null);
  }
  assert.equal(detachedWorldPanel('?world-panel=unknown', 'world-unknown'), null);
  assert.equal(detachedWorldPanel('?world-panel=__proto__', 'world-__proto__'), null);
  assert.equal(detachedWorldPanel('', 'world-cycles'), null);
});

test('fissure alert controls have a dedicated detached window label', () => {
  const search = '?world-panel=fissure-alerts';
  assert.equal(detachedWorldPanel(search, 'world-fissure-alerts')?.name, 'Réglages des alertes de rotation');
  assert.equal(detachedWorldPanel(search, 'world-fissures'), null);
});

test('the full World window has its own exact label and starts on the overview', () => {
  const search = '?world-panel=overview';
  assert.deepEqual(detachedWorldPanel(search, 'world-overview'), {
    id: 'overview', name: 'Monde', tab: 'Vue d’ensemble', full: true,
  });
  assert.equal(detachedWorldPanel(search, 'world-cycles'), null);
});
