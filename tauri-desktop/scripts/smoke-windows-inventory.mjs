import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdir, mkdtemp, readFile, rename, rm, writeFile } from 'node:fs/promises';
import { createServer } from 'node:net';
import { basename, dirname, join, win32 } from 'node:path';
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
const syntheticItem = '/Lotus/Types/Items/MiscItems/Rubedo';
let child;
let socket;
let port;
let launch = 0;
let workspaceFixtureCreated = false;

async function waitFor(description, check) {
  const deadline = Date.now() + 25_000;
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
  connection.send(JSON.stringify({ id: 1, method: 'Runtime.evaluate', params: { expression, returnByValue: true } }));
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

async function openInstalledApp() {
  const listener = createServer();
  listener.listen(0, '127.0.0.1');
  await once(listener, 'listening');
  port = listener.address().port;
  listener.close();
  await once(listener, 'close');
  child = spawn(executable, [], {
    env: {
      ...process.env,
      APPDATA: appdata,
      LOCALAPPDATA: join(synthetic, 'local'),
      WEBVIEW2_USER_DATA_FOLDER: join(synthetic, `webview-${++launch}`),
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

const clickView = name => click('nav button', name);
const clickWizard = name => click('dialog[open] button', name);
const settings = '.source-settings';
const hasText = (selector, label) => evaluate(`
  [...document.querySelectorAll(${text(selector)})].some(node => node.textContent.trim() === ${text(label)})
`);
const hasSyntheticStock = count => evaluate(`
  [...document.querySelectorAll('.inventory-table tbody tr')].some(row =>
    row.querySelector('th button')?.textContent.trim() === 'Rubedo' &&
    row.lastElementChild.textContent.trim() === ${text(String(count))})
`);

async function waitForAutomaticSource(description, expectedStatus) {
  const normalizePath = value => win32.normalize(value).toLowerCase();
  let state;
  try {
    await waitFor(description, async () => {
      const displayedPath = await evaluate(`document.querySelector('${settings} code')?.textContent.trim()`);
      state = {
        settingsVisible: await evaluate(`Boolean(document.querySelector('${settings}'))`),
        expectedStatus: await hasText(`${settings} [role="status"]`, expectedStatus),
        fixturePath: Boolean(displayedPath) && normalizePath(displayedPath) === normalizePath(snapshot),
        hasSourceError: await evaluate(`Boolean(document.querySelector('${settings} [role=alert]'))`),
      };
      return state.expectedStatus && state.fixturePath;
    });
  } catch (error) {
    console.error('Automatic source diagnostics:', state);
    throw error;
  }
}

async function writeSnapshot(raw) {
  const pending = `${snapshot}.next`;
  await writeFile(pending, raw, { flag: 'wx' });
  await rename(pending, snapshot);
}

const stock = (count, rank, forma = 1) => JSON.stringify({
  PlayerLevel: rank,
  RegularCredits: 80000,
  Affiliations: [{ Tag: 'ArbitersSyndicate', Standing: -20000, Title: -1 }],
  MiscItems: [
    { ItemType: syntheticItem, ItemCount: count },
    { ItemType: '/Lotus/Types/Items/MiscItems/Forma', ItemCount: forma },
  ],
});

const hasMasteryRank = rank => hasText('main section[aria-label="Progression du compte"] h2', `Rang de maîtrise ${rank}`);

async function exerciseInventoryAndWorkspace() {
  await mkdir(join(appdata, 'WFHelper', 'api-helper'), { recursive: true });
  await rm(preference);
  await openInstalledApp();
  await clickWizard('Suivre l’instantané');
  await waitFor('the first-run assistant to close', () => evaluate("!document.querySelector('dialog[open]')"));
  await clickView('Réglages');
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
  await writeSnapshot(stock(27, 8));
  await waitFor('the new stock after the provider replaces its file', () => hasSyntheticStock(27));
  await closeInstalledApp();

  await openInstalledApp();
  await clickView('Réglages');
  await waitForAutomaticSource('the restored automatic source', 'Inventaire chargé');
  await clickView('Inventaire');
  await waitFor('the restored synthetic stock', () => hasSyntheticStock(27));
  await clickView('Maîtrise');
  await click('main button', 'Feuille de route');
  await waitFor('the initial earned rank on the open Mastery roadmap', () => hasMasteryRank(8));
  await writeSnapshot(stock(27, 9));
  await waitFor('the new earned rank without navigating away from the Mastery roadmap', () => hasMasteryRank(9));
  console.log('Installed Windows Mastery refreshed its open roadmap from the updated inventory.');
  await clickView('Syndicats');
  await waitFor('the Arbiters rank goal control', () => evaluate(`
    (() => {
      const card = [...document.querySelectorAll('main article')].find(article =>
        [...article.querySelectorAll('h3')].some(title => title.textContent.trim() === 'Arbiters of Hexis'));
      const target = [...(card?.querySelectorAll('button') ?? [])].find(button => button.textContent.trim() === 'Rang 1');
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
  await writeSnapshot(stock(27, 9, 4));
  await waitFor('the updated Forma stock in the same sacrifice dialog', () => hasForma(4));
  await clickWizard('Fermer');
  console.log('Installed Windows Syndicates refreshed Forma stock while the sacrifice dialog stayed open.');
  await clickView('Réglages');
  await click(`${settings} button`, 'Choisir un mode d’inventaire…');
  await clickWizard('Continuer sans inventaire');
  await waitFor('the configuration dialog to close', () => evaluate("!document.querySelector('dialog[open]')"));
  await clickView('Inventaire');
  await waitFor('the disconnected inventory', () =>
    hasText('main [role="status"]', 'Aucun objet pour ces filtres.'));
  assert(await readFile(snapshot, 'utf8') === stock(27, 9, 4), 'Disconnecting modified the synthetic source.');
  console.log('Installed Windows inventory follows synthetic snapshots, survives corruption and restart, and disconnects without touching the source.');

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

async function exerciseWorldNotifications() {
  // The upgrade fixture can contain a BOM from PowerShell. Use canonical JSON
  // for this independent launch and restore the original bytes in finally.
  await writeFile(preference, JSON.stringify({ disabled: true }));
  await openInstalledApp();
  await waitFor('startup without inventory configuration', () => evaluate("!document.querySelector('dialog[open]')"));
  await clickView('Monde');
  await click('summary', 'Alertes de rotation');
  await waitFor('the Baro and Cetus notification checkboxes', () => evaluate(`
    (() => {
      const labels = [...document.querySelectorAll('.world-alerts label')];
      return ['Départ de Baro', 'Cetus'].every(text => {
        const label = labels.find(node => node.textContent.trim() === text);
        const control = label?.querySelector('input[type="checkbox"]');
        if (!control) return false;
        if (!control.checked) control.click();
        return control.checked;
      });
    })()
  `));
  const checkNotification = (...extra) => execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-File',
    'scripts/check-windows-baro-notification.ps1', '-ApplicationId', applicationId, ...extra], {
    timeout: 55_000,
    windowsHide: true,
    stdio: 'inherit',
  });
  checkNotification();
  const directory = win32.normalize(process.env.WFHELPER_SMOKE_WORLD_FIXTURE ?? '');
  assert.equal(dirname(directory).toLowerCase(), win32.normalize(process.env.RUNNER_TEMP).toLowerCase());
  assert.equal(basename(directory), 'wfhelper-world-' + process.env.GITHUB_RUN_ID);
  const alertLedger = join(roaming, applicationId, 'world-expirations.json');
  const baseline = JSON.parse(await readFile(alertLedger, 'utf8'));
  assert(!baseline.some(entry => entry.id === 'cycle-start:Cetus'), 'The initial Cetus phase scheduled a transition.');
  await click('main .eras button', 'Cycles');
  const cetusPhase = phase => evaluate(`
    [...document.querySelectorAll('main article')].some(article =>
      article.querySelector('h2')?.textContent.trim() === 'Cetus' &&
      article.querySelector('strong')?.textContent.trim() === ${text(phase)})
  `);
  await waitFor('the baseline Cetus day phase', () => cetusPhase('Jour'));
  await writeFile(join(directory, 'cetus-night'), 'night', { flag: 'wx' });
  await click('main header button', 'Actualiser');
  await waitFor('the refreshed Cetus night phase', () => cetusPhase('Nuit'));
  await clickView('Syndicats');
  checkNotification('-Cycle');
}

try {
  if (process.env.WFHELPER_SMOKE_BARO_MARKER) await exerciseWorldNotifications();
  else await exerciseInventoryAndWorkspace();
} finally {
  try {
    await closeInstalledApp();
  } finally {
    if (workspaceFixtureCreated) await rm(workspaces, { force: true });
    await writeFile(preference, originalPreference);
    await rm(synthetic, { recursive: true, force: true, maxRetries: 5, retryDelay: 250 });
  }
}
