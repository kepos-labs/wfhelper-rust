import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { once } from 'node:events';
import { fileURLToPath } from 'node:url';
import { appendFile, lstat, mkdir, mkdtemp, readFile, rename, rm, writeFile } from 'node:fs/promises';
import { createServer } from 'node:net';
import { basename, dirname, join, win32 } from 'node:path';
import { createInterface } from 'node:readline';
import { setTimeout as delay } from 'node:timers/promises';

if (process.platform !== 'win32' || process.env.GITHUB_ACTIONS !== 'true'
    || process.env.RUNNER_ENVIRONMENT !== 'github-hosted' || !process.env.RUNNER_TEMP) {
  throw new Error('This installed-app smoke requires a GitHub-hosted Windows runner.');
}

const [executable, applicationId] = process.argv.slice(2);
assert.equal(basename(executable), 'wfhelper-tauri.exe');
assert.equal(applicationId, 'lab.kepos.wfhelper');
const roaming = execFileSync('pwsh', ['-NoProfile', '-NonInteractive', '-Command',
  "[Environment]::GetFolderPath('ApplicationData')"], { encoding: 'utf8', windowsHide: true }).trim();
assert(roaming, 'The runner roaming AppData directory could not be resolved.');
const preference = join(roaming, applicationId, 'inventory-source.json');
const workspaces = join(roaming, applicationId, 'world-workspaces.json');
const originalPreference = await readFile(preference);
// Tauri resolves the known Roaming AppData folder independently of the child environment.
assert(originalPreference.toString('utf8').replace(/^\uFEFF/, '').trim() === '{"disabled":true}',
  'Expected the skip preference created by the preceding upgrade smoke.');

const synthetic = await mkdtemp(join(process.env.RUNNER_TEMP, 'wfhelper-inventory-smoke-'));
const appdata = join(synthetic, 'roaming');
const snapshot = join(appdata, 'WFHelper', 'api-helper', 'inventory.json');
const journal = join(synthetic, 'EE.log');
const syntheticItem = '/Lotus/Types/Items/MiscItems/Rubedo';
const gallium = '/Lotus/Types/Items/MiscItems/Gallium';
const blade = '/Lotus/Types/Recipes/Weapons/WeaponParts/InfTransformClawsWeaponBlade';
const bladeBlueprint = blade + 'Blueprint';
const keratinos = '/Lotus/Weapons/Infested/Melee/InfTransformClaw/InfTransformClawsWeapon';
let child;
let socket;
let port;
let launch = 0;
let workspaceFixtureCreated = false;
let offlineProxy;

async function waitFor(description, check, timeout = 25_000) {
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    if (child && (child.exitCode !== null || child.signalCode !== null)) {
      throw new Error('The installed app stopped during the inventory smoke.');
    }
    if (await check()) return;
    await delay(250);
  }
  throw new Error(`Timed out waiting for ${description}.`);
}

async function evaluate(expression, connection = socket) {
  const received = once(connection, 'message', { signal: AbortSignal.timeout(5000) });
  connection.send(JSON.stringify({ id: 1, method: 'Runtime.evaluate', params: { expression, returnByValue: true, awaitPromise: true } }));
  const [{ data }] = await received;
  const reply = JSON.parse(data);
  assert.equal(reply.id, 1, 'Expected a DevTools evaluation response.');
  assert(!reply.error && !reply.result?.exceptionDetails, 'The browser could not evaluate a smoke assertion.');
  return reply.result.result.value;
}

async function connectToPage(description, matches) {
  let page;
  await waitFor(description, async () => {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/json/list`, { signal: AbortSignal.timeout(1000) });
      page = (await response.json()).find(target => target.type === 'page' && target.webSocketDebuggerUrl
        && matches(new URL(target.url)));
      return Boolean(page);
    } catch { return false; }
  });
  const debuggerUrl = new URL(page.webSocketDebuggerUrl);
  assert.equal(debuggerUrl.origin, `ws://127.0.0.1:${port}`);
  const connection = new WebSocket(debuggerUrl);
  await once(connection, 'open', { signal: AbortSignal.timeout(5000) });
  return connection;
}

async function openInstalledApp({ reuseProfile = false, priceSource } = {}) {
  const listener = createServer();
  listener.listen(0, '127.0.0.1');
  await once(listener, 'listening');
  port = listener.address().port;
  listener.close();
  await once(listener, 'close');
  if (!reuseProfile) launch++;
  child = spawn(executable, [], {
    env: {
      ...process.env,
      ...(offlineProxy ? {
        HTTPS_PROXY: offlineProxy, HTTP_PROXY: offlineProxy, ALL_PROXY: offlineProxy,
        NO_PROXY: '127.0.0.1,localhost',
      } : {}),
      ...(priceSource ? { WFHELPER_PRICE_PILOT_URL: priceSource } : {}),
      APPDATA: appdata,
      LOCALAPPDATA: join(synthetic, 'local'),
      WFHELPER_EE_LOG: journal,
      WEBVIEW2_USER_DATA_FOLDER: join(synthetic, `webview-${launch}`),
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`,
    },
    stdio: 'ignore',
  });
  await once(child, 'spawn');
  socket = await connectToPage('the main installed WebView2 page', url => !url.searchParams.has('world-panel'));
}

async function closeInstalledApp() {
  socket?.close();
  socket = undefined;
  if (!child?.pid || child.exitCode !== null || child.signalCode !== null) return;
  const exited = once(child, 'exit', { signal: AbortSignal.timeout(12_000) });
  // Ask the verified test PID to close normally so the real WebView can release its profile.
  try {
    execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command',
      `$app = Get-Process -Id ${child.pid} -ErrorAction SilentlyContinue; if ($app) { $null = $app.CloseMainWindow() }`],
    { timeout: 5000, windowsHide: true });
  } catch {
    child.kill();
  }
  await Promise.race([exited, delay(5500)]);
  if (child.exitCode === null && child.signalCode === null) child.kill();
  await exited;
}

const text = value => JSON.stringify(value);
async function click(selector, label) {
  await waitFor(label, () => evaluate(`
    (() => {
      const button = [...document.querySelectorAll(${text(selector)})]
        .find(node => !node.disabled && node.textContent.trim() === ${text(label)});
      if (!button) return false;
      button.click();
      return true;
    })()
  `));
}

async function clickView(name) {
  await click('nav button', name);
  if (name !== 'Inventaire') return;
  await waitFor('Inventory table with all groups', () => evaluate(`
    (() => {
      const all = document.querySelector('.inventory-toolbar .eras button');
      if (!all || all.textContent.trim() !== 'Tout') return false;
      if (all.getAttribute('aria-pressed') !== 'true') { all.click(); return false; }
      const mode = document.querySelector('[data-inventory-mode]');
      if (!mode) return false;
      if (mode.getAttribute('aria-label') === 'Afficher en liste') { mode.click(); return false; }
      return mode.getAttribute('aria-label') === 'Afficher en cartes';
    })()`));
}
const clickWizard = name => click('dialog[open] button', name);
const closeSacrifice = () => click('dialog[data-sacrifice-detail][open] button[aria-label="Fermer"]', '×');
const settings = '.source-settings';
async function openSourceSettings() {
  await click('button[data-settings-category=general]', 'Général');
  await waitFor('advanced inventory source', () => evaluate(`
    (() => {
      const section = document.querySelector('.advanced-source');
      if (!section) return false;
      if (!section.open) section.querySelector('summary').click();
      return section.open;
    })()`));
}
const hasText = (selector, label) => evaluate(`
  [...document.querySelectorAll(${text(selector)})].some(node => node.textContent.trim() === ${text(label)})
`);
const hasSyntheticStock = count => evaluate(`
  [...document.querySelectorAll('.inventory-table tbody tr')].some(row =>
    row.querySelector('th button')?.textContent.trim() === 'Rubedo' &&
    row.querySelector('[data-owned]')?.textContent.trim() === ${text(String(count))})
`);

async function waitForAutomaticSource(description, expectedStatus, expectedPath = snapshot) {
  const normalizePath = value => win32.normalize(value).toLowerCase();
  let state;
  try {
    await waitFor(description, async () => {
      const displayedPath = await evaluate(`document.querySelector('${settings} code')?.textContent.trim()`);
      state = {
        settingsVisible: await evaluate(`Boolean(document.querySelector('${settings}'))`),
        expectedStatus: await hasText(`${settings} [role="status"]`, expectedStatus),
        fixturePath: Boolean(displayedPath) && normalizePath(displayedPath) === normalizePath(expectedPath),
        hasSourceError: await evaluate(`Boolean(document.querySelector('${settings} [role=alert]'))`),
      };
      return state.expectedStatus && state.fixturePath;
    });
  } catch (error) {
    console.error('Automatic source diagnostics:', state);
    throw error;
  }
}

async function writeSnapshot(raw, path = snapshot) {
  const pending = `${path}.next`;
  await writeFile(pending, raw, { flag: 'wx' });
  await rename(pending, path);
}

const stock = (count, rank, forma = 1, bladeGallium = null) => JSON.stringify({
  PlayerLevel: rank,
  RegularCredits: 80000,
  Affiliations: [
    { Tag: 'ArbitersSyndicate', Standing: -20000, Title: -1 },
    ...(bladeGallium == null ? [] : [{ Tag: 'EntratiSyndicate', Standing: 5000, Title: 1, Initiated: true }]),
  ],
  MiscItems: [
    { ItemType: syntheticItem, ItemCount: count },
    { ItemType: '/Lotus/Types/Items/MiscItems/Forma', ItemCount: forma },
    ...(bladeGallium == null ? [] : [{ ItemType: gallium, ItemCount: bladeGallium }]),
  ],
  ...(bladeGallium == null ? {} : { XPInfo: [], Recipes: [{ ItemType: bladeBlueprint, ItemCount: 1 }] }),
});

const hasMasteryRank = rank => hasText('main .roadmap-account[open] h2', `Rang de maîtrise ${rank}`);

async function exerciseMasteryCollectionFilters() {
  const filters = () => evaluate(`
    (() => {
      const category = document.querySelector('#mastery-category');
      const status = document.querySelector('#mastery-status');
      return category && status && !category.disabled && { category: category.value, status: status.value };
    })()
  `);
  await click('main button', 'Collection');
  await waitFor('the installed Collection filters', filters);
  const chooseStatus = value => evaluate(`
    (() => {
      const status = document.querySelector('#mastery-status');
      if (!status?.getClientRects().length || ![...status.options].some(option => option.value === ${text(value)})) return false;
      status.value = ${text(value)};
      status.dispatchEvent(new Event('change', { bubbles: true }));
      return true;
    })()
  `);
  await click('main [aria-label="États courants"] button', 'Manquants');
  await waitFor('no missing status without a verified mastery history', () =>
    hasText('main [role=status]', 'Un historique de maîtrise valide est nécessaire pour identifier les équipements manquants.'));
  const currentStock = JSON.parse(stock(27, 8));
  await writeSnapshot(JSON.stringify({ ...currentStock,
    XPInfo: [{ ItemType: '/Lotus/Powersuits/Rhino/Rhino', XP: 900000 }],
  }));
  await waitFor('confirmed missing rows after the mastery history arrives', () => evaluate(`
    [...document.querySelectorAll('.collection-cards .collection-state')]
      .some(state => state.textContent.trim() === 'Manquant')
  `));
  // e2e/mastery-breakdown.spec.ts at WFHelper 06fa6897 preserves counts across both presentations.
  await click('main .mastery-breakdown summary', 'Progression par catégorie');
  const breakdown = () => evaluate(`
    (() => {
      const progress = document.querySelector('.category-progress progress[aria-label="Warframes"]');
      if (!progress?.closest('details').open) return false;
      return { value: progress.value, maximum: progress.max, ring: Boolean(progress.closest('.category-ring')) };
    })()
  `);
  let bars;
  await waitFor('the Warframe category bar with one mastered Warframe', async () => {
    bars = await breakdown();
    return bars?.value === 1 && bars.maximum > 1 && !bars.ring;
  });
  await click('main button', 'Anneaux');
  const sameRing = async () => {
    const ring = await breakdown();
    return ring?.ring && ring.value === bars.value && ring.maximum === bars.maximum;
  };
  await waitFor('the same counts in the Warframe ring', sameRing);
  await clickView('Inventaire');
  await clickView('Maîtrise');
  await click('main button', 'Collection');
  await waitFor('the same ring after reopening Mastery', sameRing);
  await click('main button', 'Barres');
  await click('main summary', 'Progression par catégorie');
  console.log('Installed Windows Mastery retained the category progression counts and ring preference.');
  await writeSnapshot(JSON.stringify(currentStock));
  await waitFor('the restored unknown mastery history', () =>
    hasText('main [role=status]', 'Un historique de maîtrise valide est nécessaire pour identifier les équipements manquants.'));
  // e2e/mastery-subsumed.spec.ts at WFHelper 06fa6897 uses Ash in the same inventory field.
  const collectionNames = () => evaluate(`
    [...document.querySelectorAll('.collection-cards button.equipment-link')]
      .map(button => button.textContent.trim())
  `);
  await writeSnapshot(JSON.stringify({ ...currentStock,
    InfestedFoundry: { ConsumedSuits: [{ s: '/Lotus/Powersuits/Ninja/Ninja' }] },
  }));
  await waitFor('the installed advanced Collection filters to open', () => evaluate(`
    (() => {
      const toggle = document.querySelector('main button[aria-label="Personnaliser les filtres"]');
      if (!toggle) return false;
      if (toggle.getAttribute('aria-expanded') !== 'true') toggle.click();
      return toggle.getAttribute('aria-expanded') === 'true';
    })()
  `));
  await waitFor('the installed subsumed equipment filter', () => chooseStatus('subsumed'));
  await waitFor('Ash as the only absorbed frame', async () => {
    const names = await collectionNames();
    return names?.length === 1 && names[0] === 'Ash';
  });
  await waitFor('the installed not-subsumed equipment filter', () => chooseStatus('not-subsumed'));
  await waitFor('base frames without the absorbed frame or Prime variants', async () => {
    const names = await collectionNames();
    const total = await evaluate(`Number(document.querySelector('[data-mastery-grid]')?.dataset.itemCount)`);
    return total > 30 && names?.length > 0 && !names.includes('Ash') && names.every(name => !name.includes('Prime'));
  });
  await writeSnapshot(JSON.stringify(currentStock));
  await waitFor('no assumed Helminth status when the source field disappears', async () =>
    (await collectionNames())?.length === 0);
  console.log('Installed Windows Mastery applied Helminth filters and handled missing Helminth data.');
  await waitFor('the Warframes category and mastered status', () => evaluate(`
    (() => {
      const category = document.querySelector('#mastery-category');
      const status = document.querySelector('#mastery-status');
      if (!category || !status || category.disabled ||
          ![...category.options].some(option => option.value === 'Warframes')) return false;
      category.value = 'Warframes';
      category.dispatchEvent(new Event('change', { bubbles: true }));
      status.value = 'mastered';
      status.dispatchEvent(new Event('change', { bubbles: true }));
      return true;
    })()
  `));
  const saved = async () => {
    const state = await filters();
    return state?.category === 'Warframes' && state.status === 'mastered';
  };
  await click('main button', 'Feuille de route');
  await click('main button', 'Collection');
  await waitFor('the same Collection filters after visiting the roadmap', saved);
  await clickView('Inventaire');
  await clickView('Maîtrise');
  await waitFor('the same Collection filters after reopening Mastery', saved);
  console.log('Installed Windows Mastery preserved Collection category and status.');
}

async function exerciseMasteryNestedObjective() {
  await writeSnapshot(stock(27, 9, 4, 1));
  await clickView('Maîtrise');
  await click('main button', 'Collection');
  await waitFor('the installed Keratinos Collection control', () => evaluate(`
    (() => {
      const category = document.querySelector('#mastery-category');
      const status = document.querySelector('#mastery-status');
      const search = document.querySelector('main input[type="search"]');
      if (!category || category.disabled || !status || !search) return false;
      category.value = '';
      category.dispatchEvent(new Event('change', { bubbles: true }));
      status.value = 'all';
      status.dispatchEvent(new Event('change', { bubbles: true }));
      search.value = 'Keratinos';
      search.dispatchEvent(new Event('input', { bubbles: true }));
      return true;
    })()
  `));
  await click('main button[aria-label="Épingler Keratinos"][aria-pressed=false]', '');
  await click('main button', 'Objectifs');
  await waitFor('the scoped Keratinos objective and its nested Gallium deficit', () => evaluate(`
    (() => {
      const card = [...document.querySelectorAll('main .objective-list > li')]
        .find(node => node.querySelector('strong button')?.textContent.trim() === 'Keratinos');
      const section = [...(card?.querySelectorAll('details') ?? [])]
        .find(node => node.querySelector('summary')?.textContent.trim() === 'Besoins restants, sous-recettes comprises');
      const gallium = section?.querySelector('button[aria-label="Sources · Gallium"]');
      if (!gallium || gallium.closest('dt').nextElementSibling?.textContent.trim() !== '7 à obtenir') return false;
      section.open = true;
      return true;
    })()
  `));
  await waitFor('the same Gallium deficit on the shared coverage card', () => evaluate(`
    (() => {
      const card = [...document.querySelectorAll('.planner-material-grid [data-material-id]')]
        .find(node => node.dataset.materialId === ${text(gallium)});
      return card?.dataset.materialCoverage === '12'
        && card.querySelector('.planner-material-amount')?.textContent.includes('1 / 8')
        && card.querySelector('button[aria-label="Sources · Gallium"]');
    })()
  `));
  const galliumTrigger = 'main .objective-list > li button[aria-label="Sources · Gallium"]';
  await click(galliumTrigger, 'Gallium');
  await waitFor('the exact Gallium detail inside the current Mastery objective', () => evaluate(`
    (() => {
      const dialog = document.querySelector('main dialog[open][aria-labelledby="mastery-component-heading"]');
      return dialog?.querySelector('h2')?.textContent.trim() === 'Gallium'
        && dialog.querySelector('[data-part-quantity]')?.textContent.replace(/\\s+/g, ' ').trim() === '1 en stock · 8 requis'
        && document.querySelector('main h1')?.textContent.trim() === 'Maîtrise';
    })()
  `));
  await click('main dialog[open] button[aria-label="Fermer la fiche"]', '×');
  await waitFor('the open objective and its Gallium button regain focus', () => evaluate(`
    document.activeElement?.matches(${text(galliumTrigger)})
      && document.activeElement.closest('details')?.open === true
  `));
  await click('main button[aria-label="Retirer Keratinos"]', 'Retirer');
  await waitFor('the removed synthetic Mastery objective', () =>
    evaluate('!document.querySelector(\'main button[aria-label="Retirer Keratinos"]\')'));
  console.log('Installed Windows Mastery assigned the nested Gallium deficit to the Keratinos objective.');
  return stock(27, 9, 4, 1);
}

async function seedSyndicateRecipes() {
  const directory = join(appdata, 'WFHelper Rust');
  await mkdir(directory, { recursive: true });
  const recipe = (resultType, ItemType, ItemCount) => ({
    resultType, num: 1, consumeOnUse: true, buildPrice: 20000, buildTime: 43200,
    ingredients: [{ ItemType, ItemCount }],
  });
  const yareli = JSON.parse(await readFile(new URL('./fixtures/foundry-yareli.json', import.meta.url), 'utf8'));
  await writeFile(join(directory, 'catalogue-recettes-tauri.json'), JSON.stringify({
    '/Lotus/Types/Recipes/Components/FormaBlueprint': recipe(
      '/Lotus/Types/Items/MiscItems/Forma', '/Lotus/Types/Items/MiscItems/OrokinCell', 1),
    [bladeBlueprint]: recipe(blade, gallium, 4),
    '/Lotus/Types/Recipes/Weapons/InfTransformClawsBlueprint': recipe(keratinos, blade, 2),
    ...yareli,
  }), { flag: 'wx' });
  return yareli;
}

async function exerciseFoundrySets(recipes) {
  // Port of e2e/foundry-warframe-set-chain.spec.ts from WFHelper 06fa6897.
  const main = '/Lotus/Types/Recipes/WarframeRecipes/YareliBlueprint';
  const blueprints = [main];
  const materials = new Map();
  const add = (id, count) => materials.set(id, (materials.get(id) ?? 0) + count);
  for (const part of recipes[main].ingredients) {
    const component = Object.entries(recipes).find(([, recipe]) => recipe.resultType === part.ItemType);
    if (component) {
      blueprints.push(component[0]);
      for (const item of component[1].ingredients) add(item.ItemType, item.ItemCount * part.ItemCount);
    } else {
      add(part.ItemType, part.ItemCount);
    }
  }
  assert.equal(blueprints.length, 4, 'Yareli requires three separate component blueprints.');
  const capture = ids => JSON.stringify({
    Suits: [], RegularCredits: 1_000_000,
    Recipes: ids.map(ItemType => ({ ItemType, ItemCount: 1 })),
    MiscItems: [...materials].map(([ItemType, ItemCount]) => ({ ItemType, ItemCount })),
  });
  await writeSnapshot(capture(blueprints));
  await clickView('Fonderie');
  await click('main button', 'Recettes');
  await waitFor('the installed buildable set filter', () => evaluate(`
    (() => {
      const filter = [...document.querySelectorAll('main select')]
        .find(node => [...node.options].some(option => option.value === 'buildable-sets'));
      if (!filter) return false;
      filter.value = 'buildable-sets';
      filter.dispatchEvent(new Event('change', { bubbles: true }));
      return true;
    })()
  `));
  const hasYareli = () => hasText('main .cards article h2', 'Yareli');
  await waitFor('Yareli from the complete blueprint chain', hasYareli);
  await click('main .cards article button', 'Vérifier la chaîne');
  await waitFor('the buildable Yareli chain', () => hasText('main .chain-status', 'Fabricable avec ton stock'));
  await writeSnapshot(capture(blueprints.slice(0, -1)));
  await waitFor('Yareli disappearing from the filtered list with a blueprint missing', async () =>
    await hasText('main p[role=status]', '0 recettes') && !(await hasYareli()));
  await writeSnapshot(capture(blueprints));
  await waitFor('Yareli returning after the last blueprint is restored live', hasYareli);
  console.log('Installed Windows Foundry tracked a complete Yareli set across two live inventory changes.');
}

async function exerciseStockRevision() {
  const capture = quantity => JSON.stringify({
    PlayerLevel: 4, RegularCredits: 80000, XPInfo: [],
    Recipes: [{ ItemType: '/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeBlueprint',
      ItemCount: quantity, Tradable: true }],
  });
  const available = amount => hasText('main .stock-reservations p', `Disponibles pour la revente · ${amount}.`);
  await writeSnapshot(capture(5));
  await clickView('Inventaire');
  await waitFor('the installed Inventory search', () => evaluate(`
    (() => {
      const search = document.querySelector('main input[name=inventory]');
      if (!search) return false;
      search.value = 'RhinoPrimeBlueprint';
      search.dispatchEvent(new Event('input', { bubbles: true }));
      return true;
    })()
  `));
  await waitFor('the filtered Rhino Prime blueprint', () => evaluate(`
    (() => {
      const rows = document.querySelectorAll('main .row-name');
      if (rows.length !== 1) return false;
      rows[0].click();
      return true;
    })()
  `));
  await click('main summary', 'Stock réservé aux objectifs');
  await waitFor('an uncalculated resale quantity', () => available('Inconnu'));
  await click('main button', 'Calculer les réservations');
  await waitFor('five initially available blueprints', () => available('5'));
  await writeSnapshot(capture(3));
  await waitFor('the new stock revision invalidating the old calculation', async () =>
    await hasText('main .stock-reservations [role=status]',
      'L’instantané a changé. Recalcule les réservations pour voir les quantités à jour.')
    && await available('Inconnu'));
  await click('main button', 'Recalculer les réservations');
  await waitFor('three available blueprints after recalculation', () => available('3'));
  await click('dialog.item-dialog[open] .close-item', '×');
  await waitFor('Inventory details closed after reviewing the updated stock', () =>
    evaluate("!document.querySelector('dialog.item-dialog[open]')"));
  console.log('Installed Windows Inventory discarded stale resale availability after a live stock change.');
}

async function exerciseSyndicateRecipe() {
  await writeSnapshot(stock(27, 9, 4, 1));
  await waitFor('the updated Entrati rank goal', () => evaluate(`
    (() => {
      const card = [...document.querySelectorAll('main article')].find(article =>
        article.querySelector('h3')?.textContent.trim() === 'Entrati');
      const target = card?.querySelector('[data-syndicate-goal="2"]');
      const standing = card?.querySelector('[role="progressbar"]')?.getAttribute('aria-valuetext').replace(/\\s+/g, ' ');
      const rank = card?.querySelector('.syndicate-rank')?.textContent.trim();
      if (!target || standing !== '5 000 points' || !rank?.includes('STRANGER')) return false;
      if (target.getAttribute('aria-pressed') !== 'true') target.click();
      return true;
    })()
  `));
  await waitFor('the exact Keratinos blade sacrifice control', () => evaluate(`
    (() => {
      const button = document.querySelector('main button[aria-label="Schéma · Keratinos - Lames · fiche de sacrifice"]');
      if (!button) return false;
      button.click();
      return true;
    })()
  `));
  await click('dialog[open] summary', 'Stock protégé ou réservé · équipement non maîtrisé');
  const protection = 'Équipement non maîtrisé · 1 exemplaire(s) conservé(s) sur 2 requis.';
  await waitFor('the automatic Keratinos recommendation for the unpinned account',
    () => hasText('dialog[open] details[open] p', protection));
  await waitFor('the exact Keratinos dependency', () => evaluate(`
    [...document.querySelectorAll('dialog[open] details[open] li')].some(item =>
      item.textContent.trim() === 'Keratinos - Lames → Keratinos · 2')
  `));
  await clickWizard('Afficher l’arbre de fabrication');
  await waitFor('the crafting tree footer visible below its canvas', () => evaluate(`
    (() => {
      const dialog = document.querySelector('dialog[data-sacrifice-detail][open]');
      const viewport = dialog?.querySelector('#sacrifice-recipe-content .tree-viewport');
      const footer = dialog?.querySelector('#sacrifice-recipe-content .recipe-summary');
      if (!viewport?.clientHeight || !footer?.clientHeight || !footer.querySelector('dl')?.textContent.includes('Coût total')) return false;
      const bounds = footer.getBoundingClientRect();
      return bounds.top >= viewport.getBoundingClientRect().bottom
        && bounds.bottom <= dialog.getBoundingClientRect().bottom + 1
        && bounds.bottom <= innerHeight;
    })()
  `));
  await click('dialog[open] button[aria-label="Gallium · sources d’acquisition"]', 'Gallium');
  const hasGallium = stock => evaluate(`
    Boolean(document.activeElement?.id === 'sacrifice-component-title' &&
      document.activeElement.textContent.trim() === 'Gallium' &&
      document.activeElement.nextElementSibling?.textContent.trim() ===
        ${text(`4 requis · ${stock} en stock · ${4 - stock} manquant(s)`)})
  `);
  await waitFor('the focused Gallium component before the refresh', () => hasGallium(1));
  const changed = stock(27, 9, 4, 4);
  await writeSnapshot(changed);
  await waitFor('the same focused Gallium component updated without reopening the tree', () => hasGallium(4));
  await click('dialog[open] button', 'Revenir à l’arbre de fabrication');
  await click('dialog[open] button', 'Revenir aux détails');
  await waitFor('the sacrifice details with focus back on the tree control', () => evaluate(`
    document.activeElement?.textContent.trim() === 'Afficher l’arbre de fabrication' &&
    document.activeElement.getAttribute('aria-expanded') === 'false' &&
    document.querySelector('#sacrifice-recipe-content').hidden
  `));
  await closeSacrifice();
  await waitFor('the Keratinos sacrifice dialog to close and restore focus', () => evaluate(`
    !document.querySelector('dialog[open]') &&
      document.activeElement?.getAttribute('aria-label') === 'Schéma · Keratinos - Lames · fiche de sacrifice'
  `));
  console.log('Installed Windows Syndicates showed the Keratinos claim and refreshed its focused Gallium recipe component.');
  return changed;
}

async function exerciseSharedSyndicateSacrifice() {
  // WFHelper 06fa6897 (e2e/syndicates.spec.ts) supplies the rank-one Arbiters case.
  // Suda needs the same rank-two sacrifice, so one Forma must count only once.
  await click('main button', 'Effacer les objectifs');
  const inventory = {
    PlayerLevel: 20,
    RegularCredits: 5000,
    DailyAffiliation: 2000,
    Affiliations: [
      ...['ArbitersSyndicate', 'CephalonSudaSyndicate'].map(Tag => ({
        Tag, Standing: 10000, Title: 1, Initiated: true,
      })),
      { Tag: 'RedVeilSyndicate', Standing: 372000, Title: 5, Initiated: true },
      { Tag: 'SteelMeridianSyndicate', Title: 1, Initiated: true },
      { Tag: 'NewLokaSyndicate', Standing: 0, Title: 0 },
    ],
    MiscItems: [{ ItemType: '/Lotus/Types/Items/MiscItems/Forma', ItemCount: 1 }],
    Suits: [],
  };
  await writeSnapshot(JSON.stringify(inventory));
  for (const name of ['Arbiters of Hexis', 'Cephalon Suda']) {
    await waitFor(`the rank-two goal for ${name}`, () => evaluate(`
      (() => {
        const card = [...document.querySelectorAll('main article')]
          .find(article => article.querySelector('h3')?.textContent.trim() === ${text(name)});
        const standing = card?.querySelector('[role="progressbar"]')?.getAttribute('aria-valuetext').replace(/\\s+/g, ' ');
        if (standing !== '10 000 points') return false;
        const target = card.querySelector('[data-syndicate-goal="2"]');
        if (!target) return false;
        if (target.getAttribute('aria-pressed') !== 'true') target.click();
        return true;
      })()
    `));
  }
  await waitFor('the final Red Veil rank has a filled track and no rank goal', () => evaluate(`
    (() => {
      const card = document.querySelector('[data-syndicate-card="RedVeilSyndicate"]');
      return card?.textContent.includes('Dernier palier')
        && card.querySelector('[role="progressbar"]')?.getAttribute('aria-valuenow') === '100'
        && !card.querySelector('[data-syndicate-goal]');
    })()
  `));
  await waitFor('missing standing and observed zero remain distinct in installed Syndicates', () => evaluate(`
    (() => {
      const missing = document.querySelector('[data-syndicate-card="SteelMeridianSyndicate"]');
      const zero = document.querySelector('[data-syndicate-card="NewLokaSyndicate"]');
      return missing?.querySelector('.rank-progress')?.textContent.includes('Réputation inconnue')
        && missing.querySelector('.standing-unknown[aria-hidden="true"]')
        && !missing.querySelector('[role="progressbar"]')
        && missing.querySelector('.syndicate-rank')?.textContent.includes('Rang 1')
        && missing.querySelector('[data-syndicate-goal="2"]')
        && !missing.querySelector('[data-syndicate-goal="1"]')
        && zero?.querySelector('[role="progressbar"]')?.getAttribute('aria-valuetext') === '0 points';
    })()
  `));
  await waitFor('the rank-two credits precede the actionable Forma tile', () => evaluate(`
    (() => {
      const step = document.querySelector('[data-syndicate-card="ArbitersSyndicate"] [data-syndicate-step="2"]');
      const [credits, forma] = step?.querySelectorAll('[data-item-tile]') ?? [];
      return credits?.matches('div[data-item-tile="credits"]')
        && forma?.matches('button[data-item-tile="/Lotus/Types/Items/MiscItems/Forma"]');
    })()
  `));
  await waitFor('both rank-two sacrifices use one shared Forma', () => evaluate(`
    (() => {
      const costs = document.querySelector('.syndicate-plan');
      const forma = costs?.querySelector('[data-syndicate-total-item="/Lotus/Types/Items/MiscItems/Forma"]');
      const credits = costs?.querySelector('.plan-credits');
      return forma?.querySelector('.shortage')?.textContent.trim() === '1 / 2'
        && forma.getAttribute('aria-label').replace(/\\s+/g, ' ').includes('1 / 2 en stock · 1 manquant(s)')
        && credits?.textContent.replace(/\\s+/g, ' ').trim() === '100K 95K manquant(s)'
        && credits.getAttribute('aria-label').replace(/\\s+/g, ' ') === '100 000 crédits · 95 000 manquant(s)';
    })()
  `));
  const savedGoals = JSON.stringify({ ArbitersSyndicate: '2', CephalonSudaSyndicate: { $numberInt: '2' } });
  await clickView('Inventaire');
  // Keep the rank and lose only the standing. Neither sacrifice is optional.
  delete inventory.Affiliations[0].Standing;
  await writeSnapshot(JSON.stringify(inventory));
  await evaluate(`localStorage.setItem('wfhelper-rust:syndicate-goals', ${text(savedGoals)})`);
  await clickView('Syndicats');
  await waitFor('encoded rank-two goals recover the planned stock without rewriting the saved preferences',
    () => evaluate(`
      (() => {
        const selected = tag => document.querySelector('[data-syndicate-card="' + tag + '"] [data-syndicate-goal="2"]')
          ?.getAttribute('aria-pressed') === 'true';
        const forma = document.querySelector('.syndicate-plan [data-syndicate-total-item="/Lotus/Types/Items/MiscItems/Forma"]');
        return selected('ArbitersSyndicate') && selected('CephalonSudaSyndicate')
          && document.querySelector('[data-syndicate-card="ArbitersSyndicate"] .standing-unknown')
          && document.querySelector('.syndicate-plan .plan-pool .plan-muted')?.textContent.replace(/\\s+/g, ' ').trim() === 'Au moins 17 000 points'
          && forma?.querySelector('.shortage')?.textContent.trim() === '1 / 2'
          && localStorage.getItem('wfhelper-rust:syndicate-goals') === ${text(savedGoals)};
      })()
    `));
  await click('main button', 'Effacer les objectifs');
  await waitFor('the rank goals are cleared', () =>
    hasText('.syndicate-plan p', 'Aucun objectif de rang sélectionné.'));
  console.log('Installed Windows Syndicates aggregated two rank-two goals against one Forma.');
}

async function exerciseSidebarPersistence() {
  await clickView('Réglages');
  await click('button[data-settings-category=appearance]', 'Apparence');
  await click('main .sub-tabs button', 'Barre latérale');
  await click('main summary', 'Barre latérale');
  await waitFor('the installed sidebar width control to apply 276 pixels', () => evaluate(`
    (() => {
      const width = document.querySelector('#sidebar-width-control');
      if (!width) return false;
      width.value = '276';
      width.dispatchEvent(new Event('change', { bubbles: true }));
      return true;
    })()
  `));
  await waitFor('the new sidebar width preference', () => evaluate(
    "JSON.parse(localStorage.getItem('wfhelper-sidebar-v1'))?.width === 276"));
  await waitFor('the installed Monde sidebar control to change its label', () => evaluate(`
    (() => {
      const label = document.querySelector('input[aria-label="Libellé · Monde"]');
      if (!label) return false;
      label.value = 'Rotations CI';
      label.dispatchEvent(new Event('change', { bubbles: true }));
      return true;
    })()
  `));
  await waitFor('the new Monde label in navigation', () => hasText('nav button', 'Rotations CI'));
  await waitFor('the installed Wiki visibility control', () => evaluate(`
    (() => {
      const wiki = document.querySelector('input[aria-label="Afficher · Wiki"]');
      if (!wiki) return false;
      if (wiki.checked) wiki.click();
      return true;
    })()
  `));
  await waitFor('the installed sidebar collapses with Home on its resize control', () => evaluate(`
    (() => {
      const grip = document.querySelector('.sidebar-grip');
      if (!grip || grip.offsetWidth === 0) return false;
      grip.dispatchEvent(new KeyboardEvent('keydown', { key: 'Home', bubbles: true }));
      return true;
    })()
  `));
  const compactPreferences = `
    (() => {
      const toggle = document.querySelector('.sidebar-toggle');
      const buttons = [...document.querySelectorAll('nav button')];
      return toggle?.getAttribute('aria-expanded') === 'false'
        && buttons.some(button => button.textContent.trim() === 'Rotations CI')
        && !buttons.some(button => button.textContent.trim() === 'Wiki');
    })()
  `;
  await waitFor('compact navigation with the edited labels and visibility', () => evaluate(compactPreferences));
  await closeInstalledApp();
  await openInstalledApp({ reuseProfile: true });
  await waitFor('the same compact navigation after reopening the installed app', () => evaluate(compactPreferences));
  await waitFor('the saved expanded sidebar can be reopened', () => evaluate(`
    (() => {
      const toggle = document.querySelector('button.sidebar-toggle');
      if (toggle?.getAttribute('aria-expanded') !== 'false') return false;
      toggle.click();
      return true;
    })()
  `));
  await clickView('Réglages');
  await click('button[data-settings-category=appearance]', 'Apparence');
  await click('main .sub-tabs button', 'Barre latérale');
  await click('main summary', 'Barre latérale');
  await waitFor('the previous expanded width after reopening', () =>
    evaluate("document.querySelector('#sidebar-width-control')?.value === '276'"));
  await click('main button', 'Rétablir la barre latérale');
  await waitFor('restored sidebar defaults', () => evaluate(`
    document.querySelector('#sidebar-width-control')?.value === '300'
      && [...document.querySelectorAll('nav button')].some(button => button.textContent.trim() === 'Wiki')
      && [...document.querySelectorAll('nav button')].some(button => button.textContent.trim() === 'Monde')
  `));
  console.log('Installed Windows sidebar restored compact mode, width, labels and visibility after reopening, then reset to defaults.');
}

async function exerciseNativeRivenPreview() {
  const fixture = {
    name: 'Kuva Bramma CI',
    rank: 0,
    rerolls: 12,
    grade: 'A+',
    attributes: [
      { label: 'Chance critique', positive: true, value: '+82,5 %', grade: 'S' },
      { label: 'Dégâts aux Grineer', positive: false, value: '×0,7', grade: 'B-' },
    ],
  };
  const probe = fileURLToPath(new URL('./read-windows-overlay.ps1', import.meta.url));
  const probeProcess = spawn('pwsh', [
    '-NoProfile', '-NonInteractive', '-File', probe, '-OwnerProcessId', String(child.pid),
    '-Interactive',
  ], { windowsHide: true, stdio: ['pipe', 'pipe', 'inherit'] });
  const probeLines = createInterface({ input: probeProcess.stdout });
  const panels = async () => {
    const response = once(probeLines, 'line', { signal: AbortSignal.timeout(20_000) });
    probeProcess.stdin.write('read\n');
    const [line] = await response;
    return JSON.parse(line);
  };
  const toggle = (payload, comparison = null) => evaluate(`
    window.__TAURI_INTERNALS__.invoke('overlay_riven_preview', {
      payload: ${text(payload)}, comparison: ${text(comparison)}
    }).then(() => true)
  `);
  const savedLayout = await evaluate("window.__TAURI_INTERNALS__.invoke('overlay_layout', { panel: 'rivens' })");
  const saveLayout = layout => evaluate(`
    window.__TAURI_INTERNALS__.invoke('save_overlay_layout', { panel: 'rivens', layout: ${text(layout)} })
  `);
  try {
    assert.equal((await panels()).length, 0, 'Expected a clean native preview before the Riven test.');
    const updated = await saveLayout({ ...savedLayout, opacity: 60 });
    assert.equal(updated.opacity, 60);
    await toggle(fixture);
    console.log('Initial installed Riven panel:', JSON.stringify(await panels()));
    let singleWidth;
    await waitFor('the installed native Riven overlay', async () => {
      const windows = await panels();
      const panel = windows.find(window => window.Visible && window.Text.startsWith('Riven · Kuva Bramma CI'));
      if (!panel) return false;
      assert.equal(windows.length, 1, 'Expected exactly one Riven panel.');
      assert(panel.Text.includes('Jet actuel · Note A+') && panel.Text.includes('Rang 0 · 12 relances'));
      assert(panel.Text.includes('Bonus · Chance critique') && panel.Text.includes('+82,5 % · S'));
      assert(panel.Text.includes('Malus · Dégâts aux Grineer') && panel.Text.includes('×0,7 · B-'));
      assert((panel.ExtendedStyle & 0x08000000) !== 0, 'Expected WS_EX_NOACTIVATE.');
      assert((panel.ExtendedStyle & 0x20) !== 0, 'Expected WS_EX_TRANSPARENT.');
      assert.equal(panel.Alpha, 153, 'Expected 60% opacity on the native panel.');
      singleWidth = panel.Width;
      return true;
    });
    await toggle(fixture, { ...fixture, rank: 6, rerolls: 4, grade: 'B-' });
    await waitFor('the installed two-column Riven preview', async () => (await panels()).some(panel =>
      panel.Visible && panel.Text.startsWith('Riven · Kuva Bramma CI')
      && panel.Width > singleWidth && panel.Alpha === 153
      && (panel.ExtendedStyle & 0x08000020) === 0x08000020));
    await toggle(fixture);
    await waitFor('the installed single Riven preview after closing comparison', async () => (await panels()).some(panel =>
      panel.Visible && panel.Width === singleWidth && panel.Text.includes('Jet actuel · Note A+')));
  } finally {
    try {
      await toggle(null);
      await waitFor('the installed Riven overlay to be destroyed', async () => (await panels()).length === 0);
    } finally {
      probeLines.close();
      probeProcess.stdin.end();
      await saveLayout(savedLayout);
    }
  }
  console.log('Installed Windows Riven preview opened one roll, expanded for comparison, returned to one roll, and closed the click-through non-activating panel.');
}

async function exerciseManagedHelper() {
  const helperDir = join(appdata, applicationId, 'api-helper');
  const helper = join(helperDir, 'warframe-api-helper.exe');
  const managedSnapshot = join(helperDir, 'inventory.json');

  const started = Math.floor(Date.now() / 1000) * 1000;
  const date = new Date(started);
  const utc = date.toUTCString().replace(/^([A-Za-z]+), (\d+) ([A-Za-z]+) (\d+) (\S+) GMT$/, '$1 $3 $2 $5 $4');
  await writeFile(journal, `0.000 Sys [Diag]: Current time: fixture [UTC: ${utc}]\n`);
  await openInstalledApp();
  await clickView('Réglages');
  await click('button[data-settings-category=inventory]', 'Inventaire et Maîtrise');
  await waitFor('six item preferences', () => evaluate(`
    document.querySelectorAll('[data-item-setting] input').length === 6`));
  await evaluate(`document.querySelector('[data-item-setting=M] input').click()`);
  await openSourceSettings();
  await click('button[data-settings-category=inventory]', 'Inventaire et Maîtrise');
  await waitFor('independent badge preferences after reopening', () => evaluate(`
    ['M','C','F','V'].every(letter =>
      document.querySelector('[data-item-setting=' + letter + '] input')?.checked === (letter !== 'M'))`));
  await evaluate(`document.querySelector('[data-item-setting=M] input').click()`);
  await openSourceSettings();
  await click(`${settings} button`, 'Choisir un mode d’inventaire…');
  await waitFor('the available helper download in Inventory Setup', () =>
    hasText('dialog[open] button', 'Télécharger le helper'));
  await assert.rejects(lstat(helper), { code: 'ENOENT' });

  await clickWizard('Télécharger le helper');
  await waitFor('verified helper version 1.1.2 in Inventory Setup', async () => {
    if (await hasText('dialog[open] button', 'Réessayer le téléchargement')) {
      throw new Error('The packaged application reported a helper download failure.');
    }
    return evaluate(`
      [...document.querySelectorAll('dialog[open] [role="status"]')].some(node =>
        node.textContent.includes('Helper 1.1.2 téléchargé.'))
    `);
  }, 65_000);
  assert((await lstat(helper)).isFile(), 'The packaged application did not install a regular file.');
  const bytes = await readFile(helper);
  assert.equal(bytes.length, 912_896, 'Unexpected size for the pinned Windows helper.');
  assert.equal(createHash('sha256').update(bytes).digest('hex'),
    '549814f2a13f6f0754fdf25a8611ba05a897ce45b66802c641a9982ae99e28fc',
    'Unexpected SHA-256 for the pinned Windows helper.');
  await assert.rejects(lstat(managedSnapshot), { code: 'ENOENT' });

  await clickWizard('Suivre l’instantané');
  await waitFor('the inventory configuration dialog to close', () => evaluate("!document.querySelector('dialog[open]')"));
  // Time for the watcher to start tailing while the source is selected.
  await clickView('Réglages');
  await openSourceSettings();
  await waitForAutomaticSource('the unavailable inventory before the first export', 'Aucun inventaire disponible');
  await delay(4500);
  await writeSnapshot(stock(31, 8), managedSnapshot);
  const uptime = ((Date.now() - started) / 1000).toFixed(3);
  await appendFile(journal, `${uptime} Script [Info]: ThemedMainMenu.lua: MainMenu::LoginDone result=true\n`);
  await waitForAutomaticSource('the inventory appearing in the open settings', 'Inventaire chargé', managedSnapshot);
  await clickView('Inventaire');
  await waitFor('stock from the managed snapshot on the open Inventory view', () => hasSyntheticStock(31));
  await writeSnapshot(stock(47, 8), managedSnapshot);
  await waitFor('a second managed snapshot without reconnecting the source', () => hasSyntheticStock(47));
  await clickView('Réglages');
  await openSourceSettings();
  await waitForAutomaticSource('the managed automatic inventory source', 'Inventaire chargé', managedSnapshot);

  await clickView('Inventaire');
  await mkdir(dirname(snapshot), { recursive: true });
  await writeSnapshot(stock(53, 8), snapshot);
  await waitFor('a newer snapshot in the Electron helper folder', () => hasSyntheticStock(53));
  await writeSnapshot('{"MiscItems":[', managedSnapshot);
  await waitFor('the last accepted stock across a corrupt newer export', async () =>
    await hasSyntheticStock(53) && await evaluate(`
      [...document.querySelectorAll('main .notice[role=status]')].some(node =>
        node.textContent.includes('Inventaire local indisponible'))
    `));
  await clickView('Réglages');
  await openSourceSettings();
  await click('main button', 'Recharger la source automatique');
  await waitFor('the accepted export preserved when reconnecting automatic tracking', () =>
    hasText('main [role=status]', 'Source enregistrée. Dernier inventaire valide conservé.'));
  await clickView('Inventaire');
  await waitFor('the same stock after reconnecting during a failed export', () => hasSyntheticStock(53));
  await writeSnapshot(stock(61, 8), managedSnapshot);
  await waitFor('the repaired export without reopening Inventory', () => hasSyntheticStock(61));
  console.log('Installed Windows downloaded the verified Warframe API Helper 1.1.2 and followed the latest valid snapshot across the Rust and Electron helper folders.');

  const manual = join(synthetic, 'manual-inventory.json');
  await writeSnapshot(stock(77, 8), manual);
  await clickView('Réglages');
  await openSourceSettings();
  await waitFor('the manual inventory path input', () => evaluate(`
    (() => {
      const field = document.getElementById('inventory-json-path');
      if (!field) return false;
      field.value = ${text(manual)};
      field.dispatchEvent(new Event('input', { bubbles: true }));
      return true;
    })()
  `));
  await click('main button', 'Charger ce fichier');
  await waitFor('the selected manual inventory source', () =>
    hasText(`${settings} p`, 'Fichier JSON personnalisé'));
  await clickView('Inventaire');
  await waitFor('the initial manual stock', () => hasSyntheticStock(77));
  await writeSnapshot(stock(85, 8), snapshot);
  await writeSnapshot(stock(82, 8), manual);
  await waitFor('the manual source updating with a concurrent helper export', () => hasSyntheticStock(82));
  await closeInstalledApp();
  await openInstalledApp({ reuseProfile: true });
  await clickView('Inventaire');
  await waitFor('the manual source retaining priority after restart', () => hasSyntheticStock(82));
  assert.equal(await readFile(manual, 'utf8'), stock(82, 8), 'The installed app modified the imported file.');
  console.log('Installed Windows kept the explicitly imported JSON across helper updates and a restart.');
}

async function exerciseInventoryAndWorkspace() {
  await mkdir(join(appdata, 'WFHelper', 'api-helper'), { recursive: true });
  const yareli = await seedSyndicateRecipes();
  await rm(preference);
  await openInstalledApp();
  await clickWizard('Suivant');
  await clickWizard('Suivre l’instantané');
  await waitFor('the first-run assistant waiting for a real inventory', () =>
    hasText('dialog[open] [role=status]', 'En attente de l’inventaire'));
  await clickWizard('Réessayer');
  await waitFor('a missing snapshot to keep the assistant open after retry', () =>
    hasText('dialog[open] [role=status]', 'En attente de l’inventaire'));
  await clickWizard('Continuer avec le suivi automatique');
  await waitFor('the first-run assistant to close', () => evaluate("!document.querySelector('dialog[open]')"));
  await clickView('Réglages');
  await openSourceSettings();
  await waitForAutomaticSource('the missing automatic snapshot', 'Aucun inventaire disponible');
  await clickView('Inventaire');
  await writeSnapshot(stock(12, 8));
  await waitFor('the first synthetic stock on the open Inventory view', () => hasSyntheticStock(12));
  await writeSnapshot('{"MiscItems":[');
  await waitFor('a rejection warning with the last valid stock still visible', async () => {
    const warning = await evaluate(`
      [...document.querySelectorAll('main .notice[role=status]')].some(node =>
        node.textContent.includes('Inventaire local indisponible'))
    `);
    return warning && await hasSyntheticStock(12);
  });
  await clickView('Réglages');
  await openSourceSettings();
  await click('main button', 'Recharger la source automatique');
  await waitFor('the retained inventory confirmation after reselecting automatic tracking', () =>
    hasText('main [role=status]', 'Source enregistrée. Dernier inventaire valide conservé.'));
  await clickView('Inventaire');
  await waitFor('the same stock after reselecting the active automatic source', () => hasSyntheticStock(12));
  await writeSnapshot(stock(27, 8));
  await waitFor('the new stock after the provider replaces its file', () => hasSyntheticStock(27));
  await closeInstalledApp();

  await openInstalledApp();
  await clickView('Réglages');
  await openSourceSettings();
  await waitForAutomaticSource('the restored automatic source', 'Inventaire chargé');
  await exerciseSidebarPersistence();
  await exerciseNativeRivenPreview();
  await clickView('Inventaire');
  await waitFor('the restored synthetic stock', () => hasSyntheticStock(27));
  await clickView('Maîtrise');
  await exerciseMasteryCollectionFilters();
  await click('main button', 'Feuille de route');
  await click('main .roadmap-account summary', 'Progression du compte');
  await waitFor('the initial earned rank on the open Mastery roadmap', () => hasMasteryRank(8));
  await writeSnapshot(stock(27, 9));
  await waitFor('the new earned rank without navigating away from the Mastery roadmap', () => hasMasteryRank(9));
  console.log('Installed Windows Mastery refreshed its open roadmap from the updated inventory.');
  await clickView('Syndicats');
  await waitFor('the Arbiters rank goal control', () => evaluate(`
    (() => {
      const card = [...document.querySelectorAll('main article')].find(article =>
        [...article.querySelectorAll('h3')].some(title => title.textContent.trim() === 'Arbiters of Hexis'));
      const target = card?.querySelector('[data-syndicate-goal="1"]');
      if (!target) return false;
      target.click();
      return true;
    })()
  `));
  await waitFor('the Forma sacrifice control', () => evaluate(`
    (() => {
      const button = document.querySelector('main button[aria-label="Forma · fiche de sacrifice"]');
      if (!button) return false;
      button.click();
      return true;
    })()
  `));
  const hasForma = count => evaluate(`
    document.querySelector('dialog[open] [aria-label="Quantités du sacrifice"] dd')?.textContent.trim() === ${text(String(count))}
  `);
  await waitFor('the initial Forma stock in the open sacrifice', () => hasForma(1));
  await waitFor('the Orokin Cell component of Forma', () => evaluate(`
    (() => {
      const part = [...document.querySelectorAll('dialog[open] .component-list button')]
        .find(node => node.firstElementChild.textContent.trim() === 'Cellule Orokin');
      if (!part) return false;
      if (part.getAttribute('aria-pressed') !== 'true') part.click();
      return true;
    })()
  `));
  const hasCell = count => evaluate(`
    document.querySelector('dialog[open] #part-title')?.textContent.trim() === 'Cellule Orokin' &&
    [...document.querySelectorAll('dialog[open] .part-panel header p')]
      .some(node => node.textContent.trim() === ${text(`En stock · ${count}/1`)})
  `);
  await waitFor('the selected ingredient with empty stock', () => hasCell(0));
  const updated = JSON.parse(stock(27, 9, 4));
  updated.MiscItems.push({ ItemType: '/Lotus/Types/Items/MiscItems/OrokinCell', ItemCount: 17 });
  await writeSnapshot(JSON.stringify(updated));
  await waitFor('the updated Forma stock in the same sacrifice dialog', () => hasForma(4));
  await waitFor('the same selected ingredient with refreshed stock', () => hasCell(17));
  await closeSacrifice();
  console.log('Installed Windows Syndicates refreshed Forma stock while the sacrifice dialog stayed open.');
  await waitFor('the Forma sacrifice dialog to close', () => evaluate("!document.querySelector('dialog[open]')"));
  await exerciseSyndicateRecipe();
  await exerciseSharedSyndicateSacrifice();
  await exerciseFoundrySets(yareli);
  await exerciseStockRevision();
  const lastSnapshot = await exerciseMasteryNestedObjective();
  await clickView('Réglages');
  await openSourceSettings();
  await click(`${settings} button`, 'Choisir un mode d’inventaire…');
  await clickWizard('Continuer sans inventaire');
  await waitFor('the configuration dialog to close', () => evaluate("!document.querySelector('dialog[open]')"));
  await clickView('Inventaire');
  await waitFor('the disconnected inventory', () =>
    hasText('main [role="status"]', 'Aucun objet pour ces filtres.'));
  assert(await readFile(snapshot, 'utf8') === lastSnapshot, 'Disconnecting modified the synthetic source.');
  console.log('Installed Windows inventory follows synthetic snapshots, survives corruption and restart, and disconnects without touching the source.');
  await exerciseDetachedAlertSettings();
  await exerciseDetachedWorld();
  await exerciseWorldTrackerSearch();

  await closeInstalledApp();
  await writeFile(workspaces, JSON.stringify({
    entries: [{ name: 'CI Cycles', panels: { cycles: { bounds: null, pinned: true } } }],
    restore_on_launch: 'CI Cycles',
  }), { flag: 'wx' });
  workspaceFixtureCreated = true;
  await openInstalledApp();
  const cycles = await connectToPage('the automatically restored Cycles window',
    url => url.searchParams.get('world-panel') === 'cycles');
  try {
    await waitFor('the restored Cycles page and its saved pin', () => evaluate(`
      document.querySelector('#detached-pin')?.checked === true &&
      [...document.querySelectorAll('h1,h2')].some(heading => heading.textContent.trim() === 'Cycles planétaires')
    `, cycles));
    console.log('Installed Windows app restored the selected Cycles workspace and its pin at startup.');
  } finally {
    cycles.close();
  }
}

async function exerciseUpgradedTradeLedger() {
  await openInstalledApp();
  try {
    await clickView('Analyse des échanges');
    await click('main summary', 'Coût de revient des ventes');
    await waitFor('FIFO totals read from the ledger preserved by the upgrade', () => evaluate(`
      JSON.stringify([...document.querySelectorAll('dl[aria-label="Coût de revient estimé"] dd')]
        .map(cell => cell.textContent.trim().replace(/\\s+/g, ' '))) ===
        JSON.stringify(['2', '1', '40,00 p', '20,00 p'])
    `));
    console.log('Installed Windows upgrade retained the ledger and recalculated its FIFO totals.');
    await click('.trade-range-presets button', 'Tout');
    await waitFor('category revenue and expenses from the upgraded ledger', () => evaluate(`
      JSON.stringify([...document.querySelectorAll('[data-analysis-type="other"] td')]
        .map(cell => cell.textContent.trim()).slice(0, 3)) === JSON.stringify(['90', '40', '50']) &&
      document.querySelector('[data-analysis-worth] strong')?.textContent.trim() === '90'
    `));
    await click('[data-analysis-types] button', 'Modifier les catégories');
    await waitFor('the two purchases and sale share one category key', () => evaluate(`
      document.querySelectorAll('dialog[open] input[list="analysis-category-options"]').length === 1
    `));
    await click('dialog[open] button', 'Fermer');
  } finally {
    await closeInstalledApp();
  }
}

async function exerciseDetachedAlertSettings() {
  await clickView('Monde');
  await click('main button', 'Autres vues');
  await click('main .world-secondary button', 'Fissures');
  await click('summary', 'Alertes de rotation');
  await click('.world-alerts button', 'Ouvrir les alertes en fenêtre');
  const alerts = await connectToPage('the detached rotation alert settings', url =>
    url.searchParams.get('world-panel') === 'fissure-alerts');
  const value = connection => evaluate('document.querySelector("#rotation-minutes")?.value', connection);
  const setValue = (connection, minutes) => evaluate(`
    (() => {
      const control = document.querySelector('#rotation-minutes');
      control.value = ${text(minutes)};
      control.dispatchEvent(new Event('change', { bubbles: true }));
      return true;
    })()
  `, connection);
  try {
    await waitFor('the standalone alert controls', () => value(alerts));
    const original = await value(socket);
    assert.ok(original, 'Expected the main rotation alert control.');
    const changed = original === '5' ? '15' : '5';
    await setValue(alerts, changed);
    await waitFor('the main alert settings to follow the detached window', async () => await value(socket) === changed);
    await setValue(socket, original);
    await waitFor('the detached alert settings to follow the main window', async () => await value(alerts) === original);
    await waitFor('the original alert anticipation to be persisted before restart', () => evaluate(
      `JSON.parse(localStorage.getItem('wfhelper-rust:rotation-alerts-v1'))?.settings?.minutes === ${Number(original)}`,
    ));
    console.log('Installed Windows rotation alert settings synchronized between the main and detached windows.');
  } finally {
    alerts.close();
  }
}

async function exerciseDetachedWorld() {
  await click('main header button', 'Ouvrir Monde en fenêtre');
  const world = await connectToPage('the complete detached World window', url =>
    url.searchParams.get('world-panel') === 'overview');
  try {
    await waitFor('navigation in the detached World window', () => evaluate(`
      (() => {
        const tab = [...document.querySelectorAll('[aria-label="Vues du monde"] button')]
          .find(button => button.textContent.trim() === 'Arbitrages');
        if (!tab) return false;
        tab.click();
        return true;
      })()
    `, world));
    await waitFor('the Arbitrages sub-view mounted in the detached World window', () => evaluate(`
      document.querySelector('[aria-label="Vues du monde"] button[aria-pressed="true"]')?.textContent.trim() === 'Arbitrages'
      && [...document.querySelectorAll('h2')].some(heading => heading.textContent.trim().includes('Arbitrages'))
    `, world));
    const item = { id: syntheticItem, name: 'Rubedo' };
    const bounty = {
      syndicate: 'Syndicat test', job: 'Prime synthétique', levels: [10, 20],
      stage: 'Étape finale', rotation: 'B', chance: 12.5, rarity: 'Uncommon',
    };
    const navigateFromWorld = (destination, selected) => evaluate(`
      window.__TAURI_INTERNALS__.invoke('world_open_link', ${text({ destination, item: selected })})
        .then(() => true, () => false)
    `, world);
    assert.equal(await navigateFromWorld('sources', { ...item, bounty }), true);
    await waitFor('the exact World bounty context in the main Wiki', () => evaluate(`
      (() => {
        const section = document.querySelector('[aria-labelledby="wiki-bounty-source"]');
        return section && section.textContent.includes('Prime synthétique')
          && section.textContent.includes('10–20') && section.textContent.includes('12,5');
      })()
    `));
    assert.equal(await navigateFromWorld('equipment', item), true);
    await waitFor('the linked World item in the main Mastery collection', () => evaluate(`
      document.querySelector('nav [aria-current=page]')?.textContent.includes('Maîtrise')
      && [...document.querySelectorAll('main p')].some(node =>
        node.textContent.includes('Rubedo') && node.textContent.includes('Depuis le Wiki'))
    `));
    assert.equal(await navigateFromWorld('export', item), false);
    // The following tests return to the World view after checking cross-window navigation.
    await clickView('Monde');
    console.log('Installed Windows detached World, switched to Arbitrages and routed exact Wiki and Mastery links.');
  } finally {
    world.close();
  }
}

async function exerciseWorldTrackerSearch() {
  await click('main [aria-label="Vues du monde"] button', 'Quotidien / Hebdo');
  const search = term => evaluate(`
    (() => {
      const field = document.getElementById('tracker-search');
      if (!field) return false;
      field.value = ${text(term)};
      field.dispatchEvent(new Event('input', { bubbles: true }));
      return true;
    })()
  `);
  const trackerGroup = `document.querySelector('[data-task="netracells"]')?.closest('details')`;
  await waitFor('the installed World tracker search', () => search('NETRA'));
  await waitFor('Netra alone among the tracker groups', () => evaluate(`
    document.querySelectorAll('.tracker-grid .tracker-section').length === 1 &&
    document.querySelectorAll('.tracker-grid .tracker-list > li').length === 1 &&
    (${trackerGroup})?.open
  `));
  await click('.tracker-grid summary', 'Hebdomadaires');
  await waitFor('the weekly disclosure saved after closing', () => evaluate(`
    (${trackerGroup})?.open === false &&
    JSON.parse(localStorage.getItem('wfhelper-rust:world-tracker-collapsed') ?? '[]').includes('weekly')
  `));
  assert.equal(await search(''), true);
  await waitFor('the restored daily and weekly tracker groups', () =>
    evaluate(`document.querySelectorAll('.tracker-grid .tracker-section').length > 1`));
  assert.equal(await search('NETRA'), true);
  await waitFor('the weekly disclosure retaining its closed state after filtering', () => evaluate(`
    document.querySelectorAll('.tracker-grid .tracker-section').length === 1 && (${trackerGroup})?.open === false
  `));
  await click('.tracker-grid summary', 'Hebdomadaires');
  await waitFor('the weekly disclosure saved after reopening', () => evaluate(`
    (${trackerGroup})?.open === true &&
    !JSON.parse(localStorage.getItem('wfhelper-rust:world-tracker-collapsed') ?? '[]').includes('weekly')
  `));
  assert.equal(await search(''), true);
  console.log('Installed Windows World tracker searched for Netra and retained the closed weekly section across filtering.');
}

async function exerciseWorldNotifications() {
  // The upgrade fixture can contain a BOM from PowerShell. Use canonical JSON
  // for this independent launch and restore the original bytes in finally.
  await writeFile(preference, JSON.stringify({ disabled: true }));
  await openInstalledApp();
  await waitFor('startup without inventory configuration', () => evaluate("!document.querySelector('dialog[open]')"));
  await clickView('Monde');
  await click('main button', 'Autres vues');
  await click('main .world-secondary button', 'Fissures');
  await click('summary', 'Alertes de rotation');
  await waitFor('the persisted Baro, Cetus and Varzia settings with 15-minute anticipation', () => evaluate(`
    (() => {
      const lead = document.querySelector('#rotation-minutes');
      if (!lead || ![...lead.options].some(option => option.value === '15')) return false;
      if (lead.value !== '15') {
        lead.value = '15';
        lead.dispatchEvent(new Event('change', { bubbles: true }));
      }
      const labels = [...document.querySelectorAll('.world-alerts label')];
      const active = ['Départ de Baro', 'Cetus', 'Arrivée de Baro', 'Nouvelle rotation de Varzia'].every(text => {
        const label = labels.find(node => node.textContent.trim() === text);
        const control = label?.querySelector('input[type="checkbox"]');
        if (!control) return false;
        if (!control.checked) control.click();
        return control.checked;
      });
      const settings = JSON.parse(localStorage.getItem('wfhelper-rust:rotation-alerts-v1'))?.settings;
      return active && settings?.minutes === 15 && settings.baro && settings.baroArrival
        && settings.varziaRotation && settings.cycles?.includes('Cetus');
    })()
  `));
  const marker = process.env.WFHELPER_SMOKE_BARO_MARKER;
  assert.ok(marker, 'Expected a unique installed World fixture marker.');
  const baroAt = (location, state) => evaluate(`[...document.querySelectorAll('main section p')].some(row =>
    row.textContent.includes(${text(location)}) && row.textContent.includes(${text(state)}))`);
  await click('main [aria-label="Vues du monde"] button', 'Baro');
  await click('main header button', 'Actualiser');
  try {
    await waitFor('the active departure fixture in the installed Baro view', () => baroAt(marker, 'Départ dans'));
  } catch (error) {
    console.error('Installed World status:', await evaluate(`
      [...document.querySelectorAll('main .notice,[aria-label="Vues du monde"] [aria-pressed=true]')]
        .map(row => row.textContent.trim()).filter(Boolean)
    `));
    throw error;
  }
  console.log('Installed Windows loaded the active Baro fixture with a persisted 15-minute anticipation.');
  const checkNotification = (...extra) => execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-File',
    'scripts/check-windows-baro-notification.ps1', '-ApplicationId', applicationId, ...extra], {
    timeout: 55_000,
    windowsHide: true,
    stdio: 'inherit',
  });
  checkNotification();
  await waitFor('the installed notification history unread badge', () =>
    evaluate(`Boolean(document.querySelector('button.notification-bell .bell-count'))`));
  await waitFor('the installed notification history opens from the status bar', () => evaluate(`
    (() => {
      const bell = document.querySelector('button.notification-bell');
      if (!bell) return false;
      bell.click();
      return true;
    })()
  `));
  await waitFor('the delivered Baro reminder in notification history', () => evaluate(`
    [...document.querySelectorAll('dialog[open] [data-kind="world"]')].some(entry =>
      entry.textContent.includes(${text(marker)}) && entry.textContent.includes('Départ de Baro Ki’Teer'))
  `));
  await click('dialog[open] button', 'Tout effacer');
  await waitFor('the installed history and unread badge were cleared', () =>
    evaluate(`Boolean(document.querySelector('dialog[open] .empty'))
      && !document.querySelector('button.notification-bell .bell-count')`));
  await click('dialog[open] button[aria-label="Fermer"]', '×');
  const directory = win32.normalize(process.env.WFHELPER_SMOKE_WORLD_FIXTURE ?? '');
  assert.equal(dirname(directory).toLowerCase(), win32.normalize(process.env.RUNNER_TEMP).toLowerCase());
  assert.equal(basename(directory), 'wfhelper-world-' + process.env.GITHUB_RUN_ID);
  const alertLedger = join(roaming, applicationId, 'world-expirations.json');
  const baseline = JSON.parse(await readFile(alertLedger, 'utf8'));
  assert(!baseline.some(entry => entry.id === 'cycle-start:Cetus'), 'The initial Cetus phase scheduled a transition.');
  await click('main button[aria-expanded="false"]', 'Autres vues');
  await click('main .world-secondary button', 'Cycles');
  const cetusPhase = phase => evaluate(`
    [...document.querySelectorAll('main .cycle-row')].some(row =>
      row.querySelector('strong')?.textContent.trim() === 'Cetus' &&
      row.querySelector('.cycle-phase')?.textContent.trim() === ${text(phase)})
  `);
  await waitFor('the baseline Cetus day phase', () => cetusPhase('Jour'));
  await waitFor('the Cetus bell and an independent cycle deadline of zero', () => evaluate(`
    (() => {
      const bell = document.querySelector('main .cycle-bell[aria-label="Rappels · Cetus"]');
      const input = document.querySelector('main .cycle-lead input[type="number"]');
      if (bell?.getAttribute('aria-pressed') !== 'true' || !input || input.min !== '0' || input.max !== '120') return false;
      if (input.value !== '0') {
        input.value = '0';
        input.dispatchEvent(new Event('change', { bubbles: true }));
      }
      const settings = JSON.parse(localStorage.getItem('wfhelper-rust:rotation-alerts-v1'))?.settings;
      return settings?.minutes === 15 && settings.cycleMinutes === 0;
    })()
  `));
  await writeFile(join(directory, 'cetus-night'), 'night', { flag: 'wx' });
  await click('main header button', 'Actualiser');
  await waitFor('the refreshed Cetus night phase', () => cetusPhase('Nuit'));
  await clickView('Syndicats');
  checkNotification('-Cycle');

  await clickView('Monde');
  await click('main [aria-label="Vues du monde"] button', 'Baro');
  const vendorBoundary = Date.now() + 20_000;
  const vendorBoundaryPath = join(directory, 'vendors-boundary');
  await writeFile(vendorBoundaryPath + '.tmp', String(vendorBoundary), { flag: 'wx' });
  await rename(vendorBoundaryPath + '.tmp', vendorBoundaryPath);
  const vendorLocation = marker + '-arrival';
  await click('main header button', 'Actualiser');
  await waitFor('the upcoming Baro baseline in the actual World view', () => baroAt(vendorLocation, 'Arrivée dans'));
  checkNotification('-Vendor', 'Arrival', '-Absent');
  checkNotification('-Vendor', 'Varzia', '-Absent');
  await delay(Math.max(0, vendorBoundary - Date.now() + 25));
  await writeFile(join(directory, 'vendors-next'), 'active', { flag: 'wx' });
  await click('main header button', 'Actualiser');
  await waitFor('the active Baro visit in the actual World view', () => baroAt(vendorLocation, 'Départ dans'));
  await click('main button[aria-expanded="false"]', 'Autres vues');
  await click('main .world-secondary button', 'Résurgence Prime');
  const expectedVarzia = process.env.WFHELPER_SMOKE_BARO_MARKER + '-varzia';
  await waitFor('the new Varzia rotation in the actual World view', () =>
    evaluate(`document.querySelector('main')?.textContent.includes(${text(expectedVarzia)})`));
  await click('main header button', 'Actualiser');
  await clickView('Syndicats');
  checkNotification('-Vendor', 'Arrival');
  checkNotification('-Vendor', 'Varzia');
}

async function exerciseOnlineCodex() {
  const openSources = () => click('.codex-sources:not([open]) > summary', 'Sources et profil du Codex');
  await clickView('Maîtrise');
  await click('main button', 'Codex');
  await openSources();
  await click('.codex-section summary', 'Actualisation manuelle depuis Warframe · Expérimental');
  await waitFor('the synthetic Codex profile form', () => evaluate(`
    (() => {
      const input = document.querySelector('.codex-section input[name="profile-id"]');
      if (!input) return false;
      input.value = '0123456789abcdef01234567';
      return input.checkValidity();
    })()
  `));
  await click('.codex-section form button', 'Consulter mon profil');
  await waitFor('the installed Codex showing two fetched scan records', () =>
    evaluate(`[...document.querySelectorAll('.codex-section > p')].some(row =>
      row.textContent.trim().startsWith('Profil Warframe consulté · 2 relevés'))`));
  await waitFor('the Codex search input', () => evaluate(`
    (() => {
      const search = document.querySelector('main input[type="search"]');
      if (!search) return false;
      search.value = 'Narmer Prod Crewman';
      search.dispatchEvent(new Event('input', { bubbles: true }));
      return true;
    })()
  `));
  const scansFor = (name, value) => evaluate(`[...document.querySelectorAll('.codex-grid [data-codex-entry]')].some(card =>
    card.querySelector('[data-codex-card-name]')?.textContent.trim() === ${text(name)} &&
    card.querySelector('[data-codex-scans]')?.textContent.trim() === ${text(value)})`);
  await waitFor('the base Narmer scan count', () => scansFor('Narmer Prod Crewman', '11'));
  await waitFor('the independent Eximus scan count', () => scansFor('Narmer Prod Crewman Eximus', '2'));
  const codexCooldownVisible = `[...document.querySelectorAll('[data-codex-refresh]')].some(button =>
      button.getAttribute('aria-disabled') === 'true' &&
      /^Nouvelle requête dans \\d+ s$/.test(button.textContent.trim()))`;
  await waitFor('the cooldown retaining the current Codex scans', () => evaluate(codexCooldownVisible));
  assert(await scansFor('Narmer Prod Crewman', '11'), 'An early refresh must retain the current Codex count.');
  await clickView('Inventaire');
  await clickView('Maîtrise');
  await waitFor('the previously loaded Codex profile after reopening Mastery', () => evaluate(`
    [...document.querySelectorAll('.codex-section > p')].some(row =>
      row.textContent.trim().startsWith('Profil Warframe consulté · 2 relevés')) &&
    (${codexCooldownVisible})`));
  await waitFor('the restored Codex search input', () => evaluate(`
    (() => {
      const search = document.querySelector('main input[type="search"]');
      if (!search) return false;
      search.value = 'Narmer Prod Crewman';
      search.dispatchEvent(new Event('input', { bubbles: true }));
      return true;
    })()
  `));
  await openSources();
  await click('.codex-section button', 'Revenir à l’inventaire');
  await waitFor('unknown scans after leaving the synthetic online profile', () =>
    scansFor('Narmer Prod Crewman', 'Inconnus'));
  await closeInstalledApp();

  const accountId = '0123456789abcdef01234567';
  const raw = stock(27, 9);
  const helperRoot = dirname(dirname(snapshot));
  const producerLink = join(dirname(snapshot), 'inventory.profile.json');
  await mkdir(dirname(snapshot), { recursive: true });
  await writeSnapshot(raw);
  await writeFile(producerLink, JSON.stringify({
    accountId, hash: createHash('sha256').update(raw).digest('hex'),
  }));
  await writeFile(preference, 'null');
  await openInstalledApp({ reuseProfile: true });
  await clickView('Maîtrise');
  await click('main button', 'Codex');
  await openSources();
  await click('.codex-section details:not([open]) summary', 'Actualisation manuelle depuis Warframe · Expérimental');
  await click('.codex-section details button', 'Consulter le profil associé à l’inventaire');
  await waitFor('the associated Codex scans after restart', () =>
    evaluate(`[...document.querySelectorAll('.codex-section > p')].some(row =>
      row.textContent.trim().startsWith('Profil Warframe consulté · 2 relevés'))`));
  await closeInstalledApp();
  await rm(producerLink);
  await writeFile(join(helperRoot, 'codex-profile.json'), JSON.stringify({ accountId }));
  await writeFile(join(helperRoot, 'inventory-profile-binding.json'), JSON.stringify({
    accountId, hash: createHash('sha256').update(raw).digest('hex'),
  }));
  await openInstalledApp({ reuseProfile: true });
  await clickView('Maîtrise');
  await click('main button', 'Codex');
  await waitFor('the local Codex report without a profile request after restart', () =>
    evaluate(`[...document.querySelectorAll('.codex-section > p')].some(row =>
      row.textContent.trim().startsWith('Profil Warframe consulté · 2 relevés') &&
      row.textContent.includes('Copie locale'))`));
  await writeSnapshot(stock(28, 9));
  await waitFor('the linked Codex report cleared after its inventory changed', () =>
    evaluate(`![...document.querySelectorAll('.codex-section > p')].some(row =>
      row.textContent.trim().startsWith('Profil Warframe consulté'))`));
  await closeInstalledApp();
  await openInstalledApp({ reuseProfile: true });
  await clickView('Maîtrise');
  await click('main button', 'Codex');
  await openSources();
  await click('.codex-section details:not([open]) summary', 'Actualisation manuelle depuis Warframe · Expérimental');
  await waitFor('the manual profile form for the unassociated snapshot', () => evaluate(`
    (() => {
      const input = document.querySelector('.codex-section input[name="profile-id"]');
      if (!input) return false;
      input.value = ${text(accountId)};
      return input.checkValidity();
    })()
  `));
  await click('.codex-section form button', 'Consulter mon profil');
  await click('.codex-section button', 'Associer ce profil à l’inventaire');
  await waitFor('the locally created inventory link', () =>
    evaluate(`![...document.querySelectorAll('.codex-section button')]
      .some(button => button.textContent.trim() === 'Associer ce profil à l’inventaire')`));
  await closeInstalledApp();
  await openInstalledApp({ reuseProfile: true });
  await clickView('Maîtrise');
  await click('main button', 'Codex');
  await waitFor('the explicitly linked Codex report after restart', () =>
    evaluate(`[...document.querySelectorAll('.codex-section > p')].some(row =>
      row.textContent.trim().startsWith('Profil Warframe consulté · 2 relevés') &&
      row.textContent.includes('Copie locale'))`));
  await openSources();
  await click('.codex-section summary', 'Réglages du profil Codex');
  await waitFor('the saved profile form', () => evaluate(`
    (() => {
      const input = document.querySelector('.codex-section input[name="preferred-profile-id"]');
      if (!input) return false;
      input.value = ${text(accountId)};
      return input.checkValidity();
    })()
  `));
  await click('.codex-section form button', 'Enregistrer mon profil');
  await waitFor('the saved Codex profile is acknowledged', () => hasText('.codex-section form button', 'Changer de profil'));
  await writeSnapshot(stock(29, 9));
  await closeInstalledApp();
  await openInstalledApp({ reuseProfile: true });
  await clickView('Maîtrise');
  await click('main button', 'Codex');
  await waitFor('the saved profile retains its offline report after an unmarked inventory rewrite', () =>
    evaluate(`[...document.querySelectorAll('.codex-section > p')].some(row =>
      row.textContent.trim().startsWith('Profil Warframe consulté · 2 relevés') &&
      row.textContent.includes('Copie locale'))`));
  await openSources();
  await click('.codex-section summary', 'Réglages du profil Codex');
  await click('.codex-section form button', 'Retirer le profil enregistré');
  await waitFor('the removed profile is no longer shown after the unmarked inventory rewrite', () =>
    evaluate(`![...document.querySelectorAll('.codex-section > p')].some(row =>
      row.textContent.trim().startsWith('Profil Warframe consulté'))`));
  console.log('Installed Codex profile: base and Eximus scans from a producer sidecar, cached report after restart with a legacy binding, and manual association with an unmarked inventory.');
}


async function exerciseSignedCatalog() {
  // WebView2 exposes its debugger before Tauri injects the IPC bridge.
  const status = () => evaluate("window.__TAURI_INTERNALS__?.invoke?.('catalog_status')");
  await openInstalledApp();
  await waitFor('the signed public catalogue', async () => {
    const data = await status();
    return data?.etag && !data.refreshing && !data.error;
  }, 75000);
  const first = await status();
  assert(first.recipes > 1800 && first.relics > 3000 && first.items > 6500);
  await closeInstalledApp();
  offlineProxy = 'http://127.0.0.1:9';
  try {
    await openInstalledApp();
    await waitFor('the signed catalogue after an offline restart', async () => {
      const data = await status();
      return data?.etag === first.etag && !data.refreshing && data.error;
    });
    await clickView('Réglages');
    await waitFor('the cached version in Settings', () => evaluate(`
      document.querySelector('[data-setting=catalog-status]')?.textContent.includes(${text('WFCD ' + first.wfcd)})
    `));
    await clickView('Reliques');
    await waitFor('the offline relic planner', () => evaluate("!!document.querySelector('#relic-query')"));
    // The pinned 1.1276.6 tables do not include this relic. No inventory is connected.
    for (const query of ['videfictif', 'Voruna']) {
      await evaluate(`(() => {
        const field = document.querySelector('#relic-query');
        field.value = ${text(query)};
        field.dispatchEvent(new Event('input', { bubbles: true }));
      })()`);
      await waitFor('offline reward search for ' + query, () => evaluate(query === 'videfictif'
        ? "document.body.innerText.includes('Aucune relique pour ces filtres')"
        : "!!document.querySelector('[aria-label=\"Détails · Axi C13\"]')"));
    }
    console.log('Verified offline Axi C13 reward search without inventory.');
  } finally {
    await closeInstalledApp();
    offlineProxy = undefined;
  }
}

async function exerciseOfflineMasteryPrices() {
  const local = execFileSync('pwsh', ['-NoProfile', '-NonInteractive', '-Command',
    "[Environment]::GetFolderPath('LocalApplicationData')"], { encoding: 'utf8', windowsHide: true }).trim();
  assert(local, 'The runner LocalAppData directory could not be resolved.');
  const cacheDirectory = join(local, applicationId);
  // Baro history shares the upstream host. Give the bulk feed its own
  // CONNECT authority and seed the corresponding snapshot::cache_path.
  const priceSource = 'https://prices.invalid/v1/snapshot';
  const marketCache = join(cacheDirectory, 'market-pilot-prices-v1-3bcdcadfeed2d0a1.json');
  const rhino = '/Lotus/Powersuits/Rhino/RhinoPrime';
  const helmet = '/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeHelmetBlueprint';
  const analogousHelmet = '/Lotus/Types/Recipes/WarframeRecipes/RhinoHelmetBlueprint';
  const now = Date.now();
  const price = (median, timestamp = now) => ({
    median, timestamp, status: 'ok', priceBasis: 'closed-volume-average-48h-v1',
  });
  const fixtures = [
    { id: helmet, value: price(17.5) },
    { id: analogousHelmet, value: price(1) },
    { id: rhino, value: price(1, now - 49 * 60 * 60 * 1000) },
  ];
  // Use only the hosted runner profile. 'wx' refuses an existing cache.
  await mkdir(cacheDirectory, { recursive: true });
  await writeFile(marketCache, JSON.stringify({
    // A current cache must make no bulk request. Legacy formats deliberately
    // request missing rank/set metadata and are covered by snapshot_tests.rs.
    version: 3, generated_at: now, checked_at: now, etag: null,
    prices: Object.fromEntries(fixtures.map(({id, value}) => [id, value])),
  }), { flag: 'wx' });
  const attemptedAuthorities = [];
  const denyExternal = createServer(connection => {
    connection.once('data', chunk => {
      attemptedAuthorities.push(chunk.toString('ascii').split('\r\n', 1)[0]);
      connection.end('HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\n\r\n');
    });
  });
  try {
    denyExternal.listen(0, '127.0.0.1');
    await once(denyExternal, 'listening');
    offlineProxy = `http://127.0.0.1:${denyExternal.address().port}`;
    await mkdir(dirname(snapshot), { recursive: true });
    await writeSnapshot(JSON.stringify({
      PlayerLevel: 15,
      XPInfo: [],
      Suits: [],
      MiscItems: [{ ItemType: syntheticItem, ItemCount: 2 },
        { ItemType: '/Lotus/Types/Items/MiscItems/OrokinCell', ItemCount: 3 }],
      Recipes: ['', 'Chassis', 'Systems'].map(part => ({
        ItemType: '/Lotus/Types/Recipes/WarframeRecipes/RhinoPrime' + part + 'Blueprint',
        ItemCount: 1,
      })),
    }));
    await writeFile(preference, JSON.stringify(snapshot));
    for (let launchNumber = 1; launchNumber <= 2; launchNumber++) {
      await openInstalledApp({ priceSource });
      await clickView('Maîtrise');
      await click('main button', 'Feuille de route');
      await click('main .roadmap-controls button[aria-disabled="false"]', 'Platine');
      await waitFor('the installed Platinum Roadmap equipment search', () => evaluate(`
        (() => {
          if (!document.querySelector('.roadmap-heading h2')?.textContent.includes('en platine')) return false;
          const search = document.querySelector('.roadmap-controls input[type="search"]');
          if (!search) return false;
          search.value = 'Rhino Prime';
          search.dispatchEvent(new Event('input', { bubbles: true }));
          return true;
        })()
      `));
      const rhinoCard = `
        [...document.querySelectorAll('main .roadmap-tile')].find(card =>
          card.querySelector('.roadmap-tile-name button, .roadmap-tile-name strong')?.textContent.trim() === 'Rhino Prime')
      `;
      await waitFor('the roadmap to open the Rhino Prime equipment detail', () => evaluate(`
        (() => {
          if (document.querySelector('.mastery-view dialog[open] #world-item-title')?.textContent.trim() === 'Rhino Prime') return true;
          const button = (${rhinoCard})?.querySelector('.card-trigger');
          if (button && button.getAttribute('aria-disabled') !== 'true') button.click();
          return false;
        })()
      `));
      await waitFor('the installed Rhino Prime part prices open', () => evaluate(`
        (() => {
          const parts = [...document.querySelectorAll('dialog[open] details')]
            .find(detail => detail.querySelector('summary')?.textContent.trim() === 'Prix des pièces');
          if (!parts) return false;
          if (!parts.open) parts.querySelector('summary')?.click();
          return parts.open;
        })()
      `));
      await waitFor('offline Rhino Prime exact Neuroptiques price', () => evaluate(`
        (() => {
          const card = (${rhinoCard});
          if (!card) return false;
          const parts = [...document.querySelectorAll('dialog[open] details[open]')]
            .find(detail => detail.querySelector('summary')?.textContent.trim() === 'Prix des pièces');
          return card.querySelector('.roadmap-tile-score span')?.innerText.trim() === '17,5p'
            && card.querySelector('.roadmap-tile-info p')?.innerText.includes('Pièces manquantes')
            && [...(parts?.querySelectorAll('li') ?? [])].some(part =>
              part.innerText.includes('Neuroptiques') && part.innerText.includes('17,5 platines par pièce'))
            && !parts?.innerText.includes('Ensemble complet ·');
        })()
      `));
      console.log(`Installed offline Mastery: exact Rhino Prime cost is 17.5 platinum (launch ${launchNumber}).`);
      await closeInstalledApp();
    }
    assert(!attemptedAuthorities.some(authority => authority.includes(new URL(priceSource).hostname + ':443')),
      'A fresh market cache should not request the bulk feed.');
  } finally {
    try {
      await closeInstalledApp();
    } finally {
      if (denyExternal.listening) {
        const closed = once(denyExternal, 'close');
        denyExternal.close();
        await closed;
      }
      offlineProxy = undefined;
      await rm(marketCache);
    }
  }
}

try {
  if (process.env.WFHELPER_SMOKE_UPGRADE_LEDGER === 'true') {
    await exerciseUpgradedTradeLedger();
  } else if (process.env.WFHELPER_SMOKE_MASTERY_CACHE === 'true') {
    if (process.env.GITHUB_REF === 'refs/heads/rust/test-electron-reuse') await exerciseSignedCatalog();
    await exerciseOfflineMasteryPrices();
  } else if (process.env.WFHELPER_SMOKE_MANAGED_HELPER === 'true') {
    await exerciseManagedHelper();
  } else if (process.env.WFHELPER_SMOKE_BARO_MARKER) {
    await exerciseWorldNotifications();
    await exerciseOnlineCodex();
  } else {
    await exerciseInventoryAndWorkspace();
  }
} finally {
  try {
    await closeInstalledApp();
  } finally {
    if (workspaceFixtureCreated) await rm(workspaces, { force: true });
    await writeFile(preference, originalPreference);
    await rm(synthetic, { recursive: true, force: true, maxRetries: 5, retryDelay: 250 });
  }
}
