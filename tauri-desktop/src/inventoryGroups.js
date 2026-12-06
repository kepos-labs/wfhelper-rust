import resourceIds from './resourceIds.json' with { type: 'json' };

export const GROUPS = [
  ['all', 'Tout'], ['parts', 'Pièces'], ['relics', 'Reliques'],
  ['mods', 'Mods'], ['arcanes', 'Arcanes'], ['equipment', 'Équipement'],
  ['pets', 'Compagnons'], ['resources', 'Ressources'], ['misc', 'Divers'],
];

const equipment = new Set([
  'Suits', 'LongGuns', 'Pistols', 'Melee', 'SpaceSuits', 'SpaceGuns', 'SpaceMelee',
  'MechSuits', 'OperatorAmps', 'Hoverboards',
]);
const pets = new Set(['Sentinels', 'SentinelWeapons', 'MoaPets', 'KubrowPets', 'KubrowPetPrints']);
const resourcesOutsideItemFolders = new Set([
  ...resourceIds,
  '/Lotus/Types/Items/OrokinCell',
  '/Lotus/Types/Items/AlloyPlate',
  '/Lotus/Types/Items/Ferrite',
  '/Lotus/Types/Gameplay/Zariman/Resources/EclipseVoidWraithItem',
]);

export function inventoryGroup({ category, id }) {
  if (equipment.has(category)) return 'equipment';
  if (pets.has(category)) return 'pets';
  if (category === 'LevelKeys' && /(?:voidprojection|\/lotus\/relics\/)/i.test(id)) return 'relics';
  if (category === 'Arcanes' || /\/(?:arcanes?|cosmeticenhancers?)\//i.test(id)) return 'arcanes';
  if (category === 'Upgrades' || category === 'RawUpgrades') return 'mods';
  if (/voidprojection|\/lotus\/relics\//i.test(id)) return 'relics';
  if (/\/(?:weaponparts|warframerecipes|warframeparts)\//i.test(id)) return 'parts';
  if (category === 'MiscItems' && !/\/Photobooth/i.test(id)
    && (resourcesOutsideItemFolders.has(id) || /\/items\/(?:miscitems|resources)\//i.test(id))) return 'resources';
  return 'misc';
}
