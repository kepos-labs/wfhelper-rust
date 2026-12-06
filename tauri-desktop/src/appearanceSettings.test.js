import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { getAppearance, getTextScale, initializeAppearance, saveAppearance, saveTextScale } from './appearanceSettings.js';

function openWindow(storage) {
  const meta = { content: 'light dark' };
  const styles = new Map();
  const style = {
    getPropertyValue: (key) => styles.get(key) ?? '',
    setProperty: (key, value) => styles.set(key, value),
    removeProperty: (key) => styles.delete(key),
  };
  const browser = {
    document: { querySelector: () => meta, documentElement: { style } },
    get localStorage() { return storage(); },
  };
  initializeAppearance(browser);
  return { browser, meta, styles };
}

test('a pinned theme starts on the next launch and System clears the override', () => {
  const values = new Map();
  const storage = () => ({
    getItem: (key) => values.get(key),
    setItem: (key, value) => values.set(key, value),
    removeItem: (key) => values.delete(key),
  });
  const first = openWindow(storage);
  assert.equal(first.meta.content, 'light dark');
  assert.equal(saveAppearance('light', first.browser), true);
  assert.equal(first.meta.content, 'light');

  const reopened = openWindow(storage);
  assert.equal(getAppearance(reopened.browser), 'light');
  assert.equal(saveAppearance('dark', reopened.browser), true);
  assert.equal(openWindow(storage).meta.content, 'dark');
  assert.equal(saveAppearance('system', reopened.browser), true);
  assert.equal(values.size, 0);
  assert.equal(openWindow(storage).meta.content, 'light dark');
});

test('unavailable storage still allows an immediate theme change', () => {
  const { browser, meta } = openWindow(() => { throw new Error('Storage disabled'); });
  assert.equal(getAppearance(browser), 'system');
  assert.equal(saveAppearance('dark', browser), false);
  assert.equal(meta.content, 'dark');
});

test('text size applies to the window, survives a restart and resets independently of the theme', () => {
  const values = new Map();
  const storage = () => ({
    getItem: (key) => values.get(key),
    setItem: (key, value) => values.set(key, value),
    removeItem: (key) => values.delete(key),
  });
  const first = openWindow(storage);
  assert.equal(getTextScale(first.browser), 100);
  assert.equal(saveAppearance('dark', first.browser), true);
  assert.equal(saveTextScale(135, first.browser), true);
  assert.equal(first.styles.get('--app-text-scale'), '1.35');

  const reopened = openWindow(storage);
  assert.equal(getTextScale(reopened.browser), 135);
  assert.equal(reopened.styles.get('--app-text-scale'), '1.35');
  assert.equal(saveTextScale(100, reopened.browser), true);
  assert.equal(reopened.styles.has('--app-text-scale'), false);
  assert.equal(getTextScale(openWindow(storage).browser), 100);
  assert.equal(openWindow(storage).meta.content, 'dark');
});

test('out-of-range stored text size is ignored and unavailable storage still allows a session change', () => {
  const invalid = openWindow(() => ({ getItem: () => '900' }));
  assert.equal(getTextScale(invalid.browser), 100);
  assert.equal(invalid.styles.has('--app-text-scale'), false);

  const temporary = openWindow(() => { throw new Error('Storage disabled'); });
  assert.equal(saveTextScale(115, temporary.browser), false);
  assert.equal(getTextScale(temporary.browser), 115);
  assert.equal(temporary.styles.get('--app-text-scale'), '1.15');
});
