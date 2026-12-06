import test from 'node:test';
import assert from 'node:assert/strict';
import { inventoryGroup } from './inventoryGroups.js';

const group = (id, category = 'MiscItems') => inventoryGroup({ category, id });

test('classic inventory paths and the Zariman resource appear in Resources', () => {
  for (const id of [
    '/Lotus/Types/Items/OrokinCell',
    '/Lotus/Types/Items/AlloyPlate',
    '/Lotus/Types/Items/Ferrite',
    '/Lotus/Types/Items/MiscItems/VoidTearDrop',
    '/Lotus/Types/Items/MiscItems/Neurode',
    '/Lotus/Types/Gameplay/Zariman/Resources/EclipseVoidWraithItem',
  ]) {
    assert.equal(group(id), 'resources', id);
  }
});

test('content outside crafting resources keeps its existing group', () => {
  assert.equal(group('/Lotus/Types/Items/MiscItems/PhotoboothTileDeepminesCave'), 'misc');
  assert.equal(group('/Lotus/Types/Items/ShipFeatureItems/ArsenalFeatureItem'), 'misc');
  assert.equal(group('/Lotus/Types/Items/SongItems/OnlyneArsenalSongItem'), 'misc');
  assert.equal(group('/Lotus/Types/Gameplay/InfestedMicroplanet/Resources/Mechs/NecromechPartChassisItem'), 'misc');
  assert.equal(group('/Lotus/Types/Gameplay/Zariman/Resources/Unknown'), 'misc');
  assert.equal(group('/Lotus/Types/Recipes/Weapons/WeaponParts/AcceltraPrimeBarrel'), 'parts');
  assert.equal(group('/Lotus/Relics/LithA1Intact', 'LevelKeys'), 'relics');
  assert.equal(group('/Lotus/Types/Items/OrokinCell', 'Consumables'), 'misc');
});

test('uses pinned resource IDs outside classic paths and excludes Necramech components', () => {
  assert.equal(group('/Lotus/Types/Gameplay/Duviri/Resource/DuviriRockItem'), 'resources');
  assert.equal(group('/Lotus/Types/Gameplay/EntratiLab/Resources/EntratiLabDogTagUncommon'), 'resources');
  assert.equal(group('/Lotus/Types/Items/Gems/Deimos/DeimosCommonOreAAlloyItem'), 'resources');
  assert.equal(group('/Lotus/Types/Gameplay/InfestedMicroplanet/Resources/Mechs/ThanomechPartSystemsItem'), 'misc');
});
