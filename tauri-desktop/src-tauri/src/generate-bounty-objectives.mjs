// Source: warframe-public-export-plus 0.6.8, ExportChallenges and French dictionary.
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { readFileSync, writeFileSync } from 'node:fs';

const require = createRequire(import.meta.url);
const root = dirname(require.resolve('warframe-public-export-plus'));
const read = file => JSON.parse(readFileSync(join(root, file), 'utf8'));
const challenges = read('ExportChallenges.json');
const dictionary = read('dict.fr.json');
const objectives = [];

for (const [id, challenge] of Object.entries(challenges)) {
  if (!/^\/Lotus\/Types\/Challenges\/(Zariman|EntratiLab|Vania)\//.test(id)) continue;
  const text = dictionary[challenge.description];
  if (!text) continue;
  const description = text.replace(/\|OPEN_COLOR\|([\s\S]*?)\|CLOSE_COLOR\|/g, '$1 · ')
    .replace(/\s+/g, ' ').trim();
  const count = challenge.requiredCount;
  if (description.includes('|COUNT|') && (!Number.isSafeInteger(count) || count <= 0)) continue;
  objectives.push([
    id,
    description.replaceAll('|COUNT|', String(count)),
  ]);
}

objectives.sort(([left], [right]) => left < right ? -1 : left > right ? 1 : 0);
writeFileSync(new URL('./bounty-objectives.json', import.meta.url), '{\n' +
  objectives.map(([id, description]) => JSON.stringify(id) + ':' + JSON.stringify(description)).join(',\n') + '\n}\n');
console.log(objectives.length + ' exact bounty objectives');
