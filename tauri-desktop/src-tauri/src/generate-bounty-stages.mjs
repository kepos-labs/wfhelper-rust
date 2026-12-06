// Usage: node generate-bounty-stages.mjs <all.json>
// Source: https://drops.warframestat.us/data/all.json
import { readFileSync, writeFileSync } from 'node:fs';

const [path] = process.argv.slice(2);
if (!path) throw new Error('Provide the WFCD all.json source.');
const source = JSON.parse(readFileSync(path, 'utf8'));
const families = {
  cetusBountyRewards: 'Cetus Bounty',
  solarisBountyRewards: 'Orb Vallis Bounty',
  deimosRewards: 'Cambion Drift Bounty',
};
const data = {};
for (const [family, suffix] of Object.entries(families)) {
  for (const row of source[family]) {
    const level = /^Level (\d+) - (\d+) (.+)$/.exec(row.bountyLevel);
    if (!level || (level[3] !== suffix && !(family === 'deimosRewards' && level[3] === 'Isolation Vault'))) continue;
    const type = level[3] === 'Isolation Vault' ? 'vault' : family;
    for (const rotation of ['A', 'B', 'C']) {
      const drops = row.rewards[rotation];
      if (!Array.isArray(drops) || !drops.length) continue;
      const key = [type, level[1], level[2], rotation].join(':');
      if (Object.hasOwn(data, key)) throw new Error('Duplicate bounty table ' + key);
      data[key] = drops.map(item => [item.stage ?? null, item.itemName, item.chance, item.rarity ?? null]);
    }
  }
}
writeFileSync(new URL('./bounty-stages.json', import.meta.url), '{\n' +
  Object.entries(data).map(([key, rows]) => JSON.stringify(key) + ':' + JSON.stringify(rows)).join(',\n') + '\n}\n');
console.log(Object.keys(data).length + ' tables');
