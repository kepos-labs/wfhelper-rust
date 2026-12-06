import { test } from 'node:test';
import assert from 'node:assert/strict';
import { exportSidebar, parseSidebarTransfer } from './sidebarTransfer.js';

test('sidebar export includes only navigation and restores exact compact preferences', () => {
  const parsed = JSON.parse(exportSidebar({
    order: ['Monde', 'Wiki'], hidden: ['Wiki'], labels: { Monde: 'Rotations' },
    compact: true, width: 276, inventoryPath: 'C:/ignored.json',
  }));
  assert.deepEqual(Object.keys(parsed.preferences).sort(), ['compact', 'hidden', 'labels', 'order', 'width']);
  const restored = parseSidebarTransfer(JSON.stringify(parsed));
  assert.equal(restored.preferences.labels.Monde, 'Rotations');
  assert.equal(restored.preferences.width, 276);
  assert.equal(restored.preferences.compact, true);
});

test('accepts only navigation from a legacy customization workspace', () => {
  const result = parseSidebarTransfer(JSON.stringify({
    kind: 'wfhelper-customization', version: 1,
    customCss: 'body { display: none; }',
    workspace: { sidebar: {
      order: ['world', 'market', 'settings'], hidden: ['market', 'settings'],
      labels: { world: 'Rotations', inventory: 'Stock' }, width: 60,
    } },
  }));
  assert.equal(result.source, 'WFHelper');
  assert(result.preferences.order.indexOf('Monde') < result.preferences.order.indexOf('Marché'));
  assert.deepEqual(result.preferences.hidden, ['Marché']);
  assert.deepEqual(result.preferences.labels, { Monde: 'Rotations', Inventaire: 'Stock' });
  assert.equal(result.preferences.compact, true);
  assert.equal(result.preferences.width, 196);
});

test('malformed, unsupported and unrelated exports cannot replace preferences', () => {
  for (const raw of ['{', 'null', '{"kind":"wfhelper-sidebar","version":2}', JSON.stringify({
    kind: 'wfhelper-customization', version: 1, workspace: { sidebar: { order: ['unknown'], hidden: [] } },
  })]) {
    assert.throws(() => parseSidebarTransfer(raw));
  }
});
