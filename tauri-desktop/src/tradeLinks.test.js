import assert from 'node:assert/strict';
import test from 'node:test';
import { tradeLinks } from './tradeLinks.js';

test('a later sale cannot restore a conflicting market link or leak its quote to another rank', () => {
  const base = { wfmSlug: 'mod', internalName: '/Lotus/A', rank: 0 };
  const entries = [base, { ...base, internalName: '/Lotus/B' }, base, { ...base, rank: 2, internalName: '' }];
  const key = row => row.wfmSlug + ':' + row.rank;
  const links = tradeLinks(entries, { mod: '/Lotus/A' }, key);
  assert.equal(links.get('mod:0'), null);
  assert.equal(links.get('mod:2'), '/Lotus/A');
  assert.equal(tradeLinks(entries, {}, key).has('mod:2'), false);
  assert.equal(tradeLinks([base], { mod: '/Lotus/B' }, key).get('mod:0'), null);
});
