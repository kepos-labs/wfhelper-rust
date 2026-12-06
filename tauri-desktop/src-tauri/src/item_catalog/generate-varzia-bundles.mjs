// Usage: node generate-varzia-bundles.mjs <ExportBundles.json from commit 3ffd4effa85c1787d3f8ea91ff4457e82379e9c8>
// Source: calamity-inc/warframe-public-export-plus, ExportBundles.json.
import { readFileSync, writeFileSync } from 'node:fs';

const source = JSON.parse(readFileSync(process.argv[2], 'utf8'));
// The official store identifies these pack IDs in its tabs and publishes their gear.
// Prefer fresh Public Export Plus records when they become available.
const verified = JSON.parse(readFileSync(new URL('./varzia-official-packs.json', import.meta.url), 'utf8'));
const prefix = '/Lotus/Types/StoreItems/Packages/MegaPrimeVault/';
const lotusPath = /^\/Lotus\/[A-Za-z0-9_/.]+$/u;
const gear = /^\/Lotus\/(?:StoreItems\/)?(?:Powersuits|Weapons|Types\/Sentinels)\//u;
const packs = Object.fromEntries(Object.entries({ ...verified.packs, ...source })
  .filter(([id]) => id.startsWith(prefix) && lotusPath.test(id))
  .map(([id, bundle]) => [id, {
    icon: lotusPath.test(bundle.icon) ? bundle.icon : undefined,
    components: (bundle.components ?? []).filter(({ typeName, purchaseQuantity }) =>
      lotusPath.test(typeName) && gear.test(typeName) && Number.isSafeInteger(purchaseQuantity) && purchaseQuantity > 0)
      .map(({ typeName, purchaseQuantity }) => ({ typeName, purchaseQuantity })),
  }]));
if (!Object.keys(packs).length) throw new Error('Public Export Plus contains no Prime Resurgence bundles.');
const lines = Object.entries(packs).sort(([first], [second]) => first.localeCompare(second))
  .map(([id, pack]) => '  ' + JSON.stringify(id) + ': ' + JSON.stringify(pack));
writeFileSync(new URL('./varzia-bundles.json', import.meta.url), '{\n' + lines.join(',\n') + '\n}\n');
