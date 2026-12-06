import assert from 'node:assert/strict';
import test from 'node:test';
import { filterOfferingGroups, verifiedOfferingSeason } from './nightwaveShop.js';

const seasonAffiliation = 'RadioLegionIntermission16Syndicate';
const catalogue = {
  seasonAffiliation,
  groups: [{
    name: 'Weapon Skins',
    sections: [
      { name: 'Blueprints', creds: 35, items: [{ name: 'Atomos Solstice Skin Blueprint' }] },
      { name: 'Finished', creds: null, items: [{ name: 'Cedo Daybreak Skin' }] },
    ],
  }],
};

test('even an online catalogue needs matching affiliation and an active season', () => {
  const season = { affiliation: seasonAffiliation, start: 5, end: 15 };
  assert.equal(verifiedOfferingSeason(catalogue, season, 5), true);
  assert.equal(verifiedOfferingSeason(catalogue, season, 15), false);
  assert.equal(verifiedOfferingSeason(catalogue, { ...season, affiliation: 'Other' }, 10), false);
  assert.equal(verifiedOfferingSeason(catalogue, { affiliation: seasonAffiliation, start: null, end: 15 }, 10), false);
  assert.equal(verifiedOfferingSeason(catalogue, null, 10), false);
  assert.equal(verifiedOfferingSeason({ groups: catalogue.groups }, season, 10), false);
});

test('search preserves matching section metadata and discards empty sections', () => {
  const [tab] = filterOfferingGroups(catalogue.groups, 'Weapon Skins', 'atomos');
  assert.deepEqual(tab.sections, [catalogue.groups[0].sections[0]]);
  assert.deepEqual(filterOfferingGroups(catalogue.groups, 'Weapon Skins', 'unknown'), []);
});
