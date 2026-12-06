// Usage: node wiki_generate_items.mjs <unpacked @wfcd/items@1.1276.6 package>
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const root = process.argv[2];
const read = (file) => JSON.parse(readFileSync(join(root, file), 'utf8'));
if (read('package.json').version !== '1.1276.6') throw Error('Expected @wfcd/items 1.1276.6');
const items = new Map();
for (const file of readdirSync(join(root, 'data/json')).filter((name) => name.endsWith('.json'))) {
  for (const item of read(`data/json/${file}`)) {
    if (item.uniqueName?.startsWith('/Lotus/') && item.name?.trim()) items.set(item.uniqueName, item);
  }
}
const rows = new Set();
const add = (name, id, parent = '') => {
  if (name && !/[\t\r\n]/.test(name)) rows.add([name.trim().toLowerCase(), id, parent].join('\t'));
};
for (const [id, item] of items) {
  if (item.name !== 'Blueprint') add(item.name, id);
  for (const component of item.components ?? []) {
    const name = items.get(component.uniqueName)?.name;
    if (name === 'Blueprint') {
      add(`${item.name} Blueprint`, component.uniqueName, id);
    } else if (name && component.uniqueName.startsWith('/Lotus/Types/Recipes/Weapons/WeaponParts/')) {
      if (!name.toLowerCase().startsWith(`${item.name.toLowerCase()} `)) {
        add(`${item.name} ${name}`, component.uniqueName);
      }
    }
  }
}
const sorted = [...rows].map((row) => Buffer.from(row)).sort(Buffer.compare);
writeFileSync(new URL('./wiki_items.tsv', import.meta.url), sorted.join('\n') + '\n');
