import { test } from 'node:test';
import assert from 'node:assert/strict';
import { normalizeSidebar, moveSidebarView, visibleSidebarViews, toggleSidebarCompact, resizeSidebar } from './sidebarPreferences.js';

test('restoring old preferences keeps new views in their default slot and settings reachable', () => {
  const saved = normalizeSidebar({
    order: ['Wiki', 'Monde', 'Wiki', 'Inconnu', 'Réglages'],
    hidden: ['Inventaire', 'Wiki', 'Réglages'],
    labels: { Wiki: '  Butin\u0000  ', Monde: 8, Inconnu: 'Supprimer' },
  });
  assert.equal(new Set(saved.order).size, 15);
  assert.equal(saved.order[saved.order.indexOf('Monde') + 1], 'Syndicats');
  assert.deepEqual(saved.hidden, ['Wiki']);
  assert.deepEqual(saved.labels, { Wiki: 'Butin' });
  assert(visibleSidebarViews(saved, 'Inventaire').includes('Réglages'));
  assert(!visibleSidebarViews(saved, 'Inventaire').includes('Wiki'));
  assert(visibleSidebarViews(saved, 'Wiki').includes('Wiki'));
});

test('moving an entry respects bounds and preserves labels and visibility', () => {
  const saved = normalizeSidebar({ hidden: ['Wiki'], labels: { Maîtrise: 'Collection' } });
  const moved = moveSidebarView(saved, 'Maîtrise', -1);
  assert.equal(moved.order.indexOf('Maîtrise'), saved.order.indexOf('Maîtrise') - 1);
  assert.equal(moved.labels.Maîtrise, 'Collection');
  assert.deepEqual(moved.hidden, ['Wiki']);
  assert.equal(moveSidebarView(saved, 'Tableau de bord', -1), saved);
});

test('compact mode preserves the preferred width and corrupt values are bounded', () => {
  const expanded = normalizeSidebar({ width: 276, compact: false, hidden: ['Wiki'] });
  const compact = toggleSidebarCompact(expanded);
  assert.equal(compact.width, 276);
  assert.equal(compact.compact, true);
  assert.deepEqual(normalizeSidebar(JSON.parse(JSON.stringify(compact))), compact);
  assert.deepEqual(toggleSidebarCompact(compact), expanded);
  assert.equal(normalizeSidebar({ width: 580 }).width, 480);
  assert.equal(normalizeSidebar({ width: 30 }).width, 150);
  assert.equal(normalizeSidebar({ width: '231', compact: 'false' }).width, 300);
  assert.equal(normalizeSidebar({ compact: 'false' }).compact, false);
});

test('resizing snaps to the rail, preserves a saved width and clamps expansion', () => {
  const saved = normalizeSidebar({ width: 196, labels: { Wiki: 'Butin' } });
  assert.equal(saved.width, 196);
  assert.deepEqual(toggleSidebarCompact(resizeSidebar(saved, 149)), saved);
  assert.equal(resizeSidebar(saved, 150).width, 150);
  assert.equal(resizeSidebar(saved, 700).width, 480);
  assert.equal(resizeSidebar(saved, Infinity), saved);
});
