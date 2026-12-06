// Usage: node generate-bounty-stages.mjs <all.json>
// Source: https://drops.warframestat.us/data/all.json
import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';

const [path] = process.argv.slice(2);
if (!path) throw new Error('Provide the WFCD all.json source.');
const source = JSON.parse(readFileSync(path, 'utf8'));
const families = {
  cetusBountyRewards: 'Cetus Bounty',
  solarisBountyRewards: 'Orb Vallis Bounty',
  deimosRewards: 'Cambion Drift Bounty',
  zarimanRewards: 'Zariman Bounty',
  entratiLabRewards: 'Entrati Lab Bounty',
  hexRewards: 'WF1999 Bounty',
};
const data = {};
for (const [family, suffix] of Object.entries(families)) {
  for (const row of source[family]) {
    const level = /^Level\s+(\d+) - (\d+) (.+)$/.exec(row.bountyLevel);
    if (!level || (level[3] !== suffix && !(family === 'deimosRewards' && level[3] === 'Isolation Vault'))) continue;
    const type = level[3] === 'Isolation Vault' ? 'vault' : family;
    for (const rotation of ['A', 'B', 'C']) {
      const drops = row.rewards[rotation];
      if (!Array.isArray(drops) || !drops.length) continue;
      // WFHelper 2.1.1 uses Oracle tier order because the Hex labels in the
      // official drop tables are ten levels lower than the in-game labels.
      const offset = family === 'hexRewards' ? 10 : 0;
      const key = [type, Number(level[1]) + offset, Number(level[2]) + offset, rotation].join(':');
      if (Object.hasOwn(data, key)) throw new Error('Duplicate bounty table ' + key);
      data[key] = drops.map(item => [item.stage ?? null, item.itemName, item.chance, item.rarity ?? null]);
    }
  }
}
const require = createRequire(import.meta.url);
const exportDirectory = dirname(require.resolve('warframe-public-export-plus'));
const regions = JSON.parse(readFileSync(join(exportDirectory, 'ExportRegions.json'), 'utf8'));
const dictionary = JSON.parse(readFileSync(join(exportDirectory, 'dict.en.json'), 'utf8'));
data.oracleNodes = Object.fromEntries(Object.entries(regions).flatMap(([id, region]) => {
  const system = dictionary[region.systemName];
  const name = dictionary[region.name];
  if (!name || !/^SolNode\d+$/.test(id)) return [];
  // These are the region systems and the Entrati Lab node deck from the
  // game's export; the other Deimos nodes are not Cavia bounties.
  const tag = system === 'Zariman' && region.missionType !== 'MT_HUB' ? 'ZarimanSyndicate'
    : system === 'Höllvania' && region.missionType !== 'MT_HUB' ? 'HexSyndicate'
    : system === 'Deimos' && /^SolNode(?:71[5-9]|72[01])$/.test(id) ? 'EntratiLabSyndicate' : null;
  return tag ? [[id, [tag, name]]] : [];
}));
writeFileSync(new URL('./bounty-stages.json', import.meta.url), '{\n' +
  Object.entries(data).map(([key, rows]) => JSON.stringify(key) + ':' + JSON.stringify(rows)).join(',\n') + '\n}\n');
console.log(Object.keys(data).length + ' tables');
