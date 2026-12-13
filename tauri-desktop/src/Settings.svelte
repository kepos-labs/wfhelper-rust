<script>
  import { onDestroy, onMount, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { getAppearance, getTextScale, saveAppearance, saveTextScale, textScaleRange } from './appearanceSettings.js';
  import { excludeFoundryClaims, saveExcludeFoundryClaims } from './syndicateSettings.js';
  import RewardCapture from './RewardCapture.svelte';
  import SidebarSettings from './SidebarSettings.svelte';
  import SettingsNotifications from './SettingsNotifications.svelte';
  import UpdateCheck from './UpdateCheck.svelte';
  import { gameLanguages, readLanguage, saveLanguage } from './itemLanguage.js';
  let gameLanguage = $state(readLanguage());
  let languageError = $state('');
  function chooseLanguage(event) {
    try {
      saveLanguage(event.currentTarget.value);
      gameLanguage = event.currentTarget.value;
      onLanguageChange();
      languageError = '';
    } catch {
      event.currentTarget.value = gameLanguage;
      languageError = 'Impossible d’enregistrer la langue des objets.';
    }
  }
  import appManifest from '../src-tauri/tauri.conf.json';
  import projectLicense from '../../LICENSE?raw';

  let { data, refresh, openInventorySetup, sidebar, applySidebar, onSources, inventoryFileChanges, onLanguageChange, catalogStatus } = $props();
  const categories = [['general', 'Général'], ['notifications', 'Notifications'], ['inventory', 'Inventaire'], ['overlay', 'Overlays'],
    ['appearance', 'Apparence'], ['about', 'À propos']];
  const appearanceTabs = [['theme', 'Thème et texte'], ['sidebar', 'Barre latérale']];
  const categoryKey = 'wfhelper-rust:settings-category';
  const appearanceKey = 'wfhelper-rust:settings-appearance-tab';
  let category = $state(readTab(categoryKey, categories));
  let appearanceTab = $state(readTab(appearanceKey, appearanceTabs));
  let visible = $state(false);
  let busy = $state(false);
  let error = $state('');
  let status = $state('');
  let excludePendingSacrifices = $state(excludeFoundryClaims());
  let sacrificePreferenceError = $state('');

  function changeSacrificePreference(event) {
    const checked = event.currentTarget.checked;
    if (saveExcludeFoundryClaims(checked)) {
      excludePendingSacrifices = checked;
      sacrificePreferenceError = '';
    } else {
      event.currentTarget.checked = excludePendingSacrifices;
      sacrificePreferenceError = 'Impossible d’enregistrer le réglage de stock.';
    }
  }
  let destroyed = false;
  const windows = navigator.userAgent.includes('Windows');
  let overlayPanel = $state('fissures');
  let overlayLoadRevision = 0;
  let overlayLayout = $state(null);
  let savedLayout = $state.raw(null);
  let layoutSaving = $state(false);
  let layoutStatus = $state('');
  let layoutError = $state('');
  const overlayCorners = [['top-left', 'En haut à gauche'], ['top-right', 'En haut à droite'],
    ['bottom-left', 'En bas à gauche'], ['bottom-right', 'En bas à droite']];
  const scales = [75, 90, 100, 110, 125, 150];
  const layoutDirty = $derived(overlayLayout?.corner !== savedLayout?.corner
    || overlayLayout?.percent !== savedLayout?.percent || overlayLayout?.opacity !== savedLayout?.opacity);
  let inventory = $state.raw(null);
  let path = $state('');
  let inventoryBusy = $state(false);
  let pickerOpen = $state(false);
  let inventoryError = $state('');
  let inventoryStatus = $state('');
  let exportBusy = $state(false);
  let exportStatus = $state('');
  let exportError = $state('');
  const sourceBusy = $derived(inventoryBusy || pickerOpen || exportBusy);
  const sourceMode = $derived(!inventory ? null : inventory.disabled ? 'none' :
    inventory.automatic ? 'helper' : inventory.aleca ? 'aleca' : 'manual');
  const sourceOptions = [
    ...(windows ? [['helper', 'Helper']] : []),
    ['manual', 'JSON'], ['aleca', 'AlecaFrame'], ['none', 'Sans inventaire'],
  ];
  let sourceHelp = $state(false);

  async function selectSource(next) {
    if (sourceBusy || next === sourceMode) return;
    inventoryError = inventoryStatus = exportError = exportStatus = '';
    if (next === 'manual') return browseInventory();
    if (next === 'aleca') return browseInventory('pick_aleca_inventory_file');
    if (next === 'helper') return changeSource(null);
    if (next !== 'none') return;
    inventoryBusy = true;
    try {
      inventory = await invoke('set_inventory_disabled', { disabled: true });
      path = '';
    } catch (reason) {
      inventoryError = String(reason);
    } finally { inventoryBusy = false; }
  }
  let appearance = $state(getAppearance());
  let appearanceError = $state('');
  let textScale = $state(getTextScale());
  let textScaleError = $state('');
  let versions = $state(null);
  let aboutError = $state('');
  const credits = [
    ['project', 'Code source de WFHelper Rust', 'Kêpos Labs · GitHub'],
    ['upstream', 'Projet d’origine', 'WFHelper v2.1.1 · GitHub'],
    ['items', 'Catalogue des objets et des reliques', 'WFCD Warframe Items · Catalogue embarqué 1.1276.6'],
    ['drops', 'Tables de butin', 'WFCD Warframe Drop Data'],
    ['world', 'État du monde', 'WFCD Warframe Worldstate Data'],
    ['browse', 'Données du jeu et icônes', 'Browse.wf · Public Export Plus'],
    ['market', 'Annonces du marché', 'Documentation de warframe.market'],
  ];

  function readTab(key, options, fallback = options[0][0]) {
    try {
      const value = localStorage.getItem(key);
      if (options.some(([id]) => id === value)) return value;
    } catch { /* The same controls remain available during this session. */ }
    return fallback;
  }

  function storeTab(key, value) {
    try { localStorage.setItem(key, value); } catch { /* Keep the current selection. */ }
  }

  function selectCategory(next) {
    if (category === 'overlay' && next !== 'overlay' && visible) void setPreview(false);
    category = next;
    storeTab(categoryKey, next);
  }

  function selectAppearanceTab(next) {
    appearanceTab = next;
    storeTab(appearanceKey, next);
  }

  function changeAppearance(event) {
    appearance = event.currentTarget.value;
    appearanceError = saveAppearance(appearance)
      ? ''
      : 'Thème appliqué pour cette session. L’enregistrement est indisponible.';
  }

  function changeTextScale(value) {
    textScale = value;
    textScaleError = saveTextScale(value)
      ? ''
      : 'Taille appliquée pour cette session. L’enregistrement est indisponible.';
  }

  onMount(() => {
    invoke('about_versions').then((value) => { if (!destroyed) versions = value; }).catch(() => {});
    if (windows) void loadOverlayLayout(overlayPanel);
  });

  $effect(() => {
    void inventoryFileChanges;
    untrack(() => refreshInventorySource(false));
  });

  async function refreshInventorySource(clearFeedback = true) {
    if (inventoryBusy || pickerOpen || exportBusy) return;
    inventoryBusy = true;
    if (clearFeedback) {
      inventoryError = '';
      inventoryStatus = '';
    }
    try { inventory = await invoke('inventory_source'); }
    catch (reason) { inventoryError = String(reason); }
    finally { inventoryBusy = false; }
  }

  async function openAboutLink(key) {
    aboutError = '';
    try { await invoke('about_open_link', { key }); }
    catch (reason) { aboutError = String(reason); }
  }

  async function changeSource(value) {
    if (inventoryBusy) return;
    inventoryBusy = true;
    inventoryError = '';
    inventoryStatus = '';
    try {
      inventory = await invoke('change_inventory_source', { path: value });
      path = '';
      inventoryStatus = inventory.state === 'ready'
        ? 'Source enregistrée. Inventaire chargé.'
        : inventory.state === 'previous'
          ? 'Source enregistrée. Dernier inventaire valide conservé.'
          : 'Source enregistrée. En attente d’un instantané valide.';
    } catch (reason) {
      inventoryError = String(reason);
    } finally { inventoryBusy = false; }
  }

  async function browseInventory(command = 'pick_inventory_file') {
    if (inventoryBusy || pickerOpen || exportBusy) return;
    pickerOpen = true;
    try {
      const selected = await invoke(command);
      if (selected !== null && !destroyed) {
        path = selected;
        await changeSource(selected);
      }
    } catch (reason) {
      inventoryError = String(reason);
    } finally { pickerOpen = false; }
  }

  async function exportInventory() {
    if (inventoryBusy || pickerOpen || exportBusy) return;
    exportBusy = true;
    exportError = '';
    exportStatus = '';
    try {
      const saved = await invoke('export_inventory');
      if (saved) {
        inventory = saved.source;
        const label = saved.previous_snapshot ? 'Dernier instantané valide exporté' : 'Inventaire exporté';
        exportStatus = `${label} · ${saved.file_name}`;
      }
    } catch (reason) {
      exportError = String(reason);
    } finally { exportBusy = false; }
  }

  async function setPreview(show) {
    if (busy) return;
    busy = true;
    error = '';
    try {
      if (show && !data) await refresh();
      const rows = show ? (data?.fissures ?? []).map(({tier, node, end}) => ({tier, node, end})) : [];
      await invoke('overlay_preview', { show, rows });
      if (show && (destroyed || category !== 'overlay')) {
        await invoke('overlay_preview', { show: false, rows: [] });
        visible = false;
      } else {
        visible = show;
        status = show ? 'Aperçu affiché.' : 'Aperçu masqué.';
      }
    } catch (reason) {
      error = String(reason);
    } finally { busy = false; }
  }

  async function loadOverlayLayout(panel) {
    const revision = ++overlayLoadRevision;
    layoutError = layoutStatus = '';
    try {
      const value = await invoke('overlay_layout', { panel });
      if (!destroyed && overlayLoadRevision === revision) {
        savedLayout = value;
        overlayLayout = { ...value };
      }
    } catch (reason) {
      if (!destroyed && overlayLoadRevision === revision) layoutError = String(reason);
    }
  }

  function chooseOverlayPanel(event) {
    overlayPanel = event.currentTarget.value;
    savedLayout = overlayLayout = null;
    void loadOverlayLayout(overlayPanel);
  }

  async function saveLayout(event) {
    event.preventDefault();
    if (!overlayLayout || !layoutDirty || layoutSaving || busy) return;
    layoutSaving = true;
    layoutError = layoutStatus = '';
    try {
      const { corner, percent, opacity } = overlayLayout;
      savedLayout = await invoke('save_overlay_layout', { panel: overlayPanel, layout: { corner, percent, opacity } });
      if (!destroyed) {
        overlayLayout = { ...savedLayout };
        layoutStatus = 'Réglages d’overlay enregistrés.';
        if (visible && overlayPanel === 'fissures') await setPreview(true);
      }
    } catch (reason) {
      if (!destroyed) layoutError = String(reason);
    } finally { layoutSaving = false; }
  }

  onDestroy(() => {
    destroyed = true;
    if (visible && !busy) invoke('overlay_preview', { show: false, rows: [] }).catch(() => {});
  });
</script>

<header><h1>Réglages</h1></header>
<div class="settings-tabs" role="group" aria-label="Rubriques des réglages">
  {#each categories as [id, label] (id)}
    <button type="button" data-settings-category={id} aria-pressed={category === id} onclick={() => selectCategory(id)}>{label}</button>
  {/each}
</div>

{#if category === 'general'}
  <div class="general-settings" data-settings-panel="general">
    <article aria-labelledby="general-language">
      <h2 id="general-language">Langue</h2>
      <label class="general-row" data-setting="game-language">
        Noms des objets
        <select value={gameLanguage} onchange={chooseLanguage}>
          <option value="auto">Suivre l’interface (français)</option>
          {#each Object.entries(gameLanguages) as [code, label]}
            <option value={code}>{label}</option>
          {/each}
        </select>
      </label>
      <p>Les traductions disponibles s’appliquent à l’inventaire, à la fonderie, à la maîtrise et aux récompenses des reliques à leur prochaine ouverture.</p>
      {#if languageError}<p class="notice" role="alert">{languageError}</p>{/if}
      {#if catalogStatus}
        <p role="status" data-setting="catalog-status">
          {#if catalogStatus.etag}
            Catalogue en cache · WFCD {catalogStatus.wfcd} · Public Export Plus {catalogStatus.pep}
          {:else}
            Catalogue intégré
          {/if}
          {#if catalogStatus.manual_recipes} · Recettes importées{/if}
          {#if catalogStatus.equipment_pending} · Redémarrez pour appliquer toutes les données du catalogue{/if}
          {#if catalogStatus.refreshing} · Vérification en cours…
          {:else if catalogStatus.error} · Mise à jour indisponible{/if}
        </p>
      {/if}
    </article>
    <article aria-labelledby="general-inventory">
      <div class="general-title">
        <h2 id="general-inventory">Inventaire</h2>
        <button type="button" aria-label="À propos des sources" aria-expanded={sourceHelp}
          aria-controls="general-source-help" onclick={() => { sourceHelp = !sourceHelp; }}>i</button>
      </div>
      <p>Choisis la source utilisée pour suivre tes objets.</p>
      <p id="general-source-help" hidden={!sourceHelp}>
        {#if windows}Helper suit le fichier inventory.json de Warframe API Helper. {/if}
        JSON et AlecaFrame utilisent le fichier local choisi. Le mode sans inventaire ne supprime aucun fichier.
      </p>
      <div class="general-row" data-setting="inventory-source">
        <div>
          Source
          {#if inventory && !inventory.disabled}
            <small title={inventory.path}>{inventory.automatic ? 'Warframe API Helper' : inventory.aleca ? 'Cache AlecaFrame' : 'Fichier JSON'}
              {#if !inventory.automatic && inventory.path} · {inventory.path.split(/[\\/]/).pop()}{/if}</small>
          {/if}
        </div>
        <div class="source-options" role="group" aria-label="Source de l’inventaire">
          {#each sourceOptions as [id, label]}
            <button type="button" disabled={sourceBusy} data-segment-value={id}
              aria-pressed={sourceMode === id} onclick={() => selectSource(id)}>{label}</button>
          {/each}
        </div>
      </div>
      {#if inventory?.disabled}<p>Le suivi des objets est suspendu. Les données du Monde restent disponibles.</p>{/if}
      {#if inventory?.warning}<p class="notice">{inventory.warning}</p>{/if}
      {#if inventoryStatus}<p role="status">{inventoryStatus}</p>{/if}
      {#if inventoryError}<p class="notice" role="alert">{inventoryError}</p>{/if}
      <div class="general-row" data-setting="inventory-export">
        <div>Exporter l’inventaire<small>Enregistre une copie locale du dernier instantané valide.</small></div>
        <button type="button" disabled={sourceBusy || !inventory || inventory.disabled || !['ready', 'previous'].includes(inventory.state)}
          onclick={exportInventory}>Exporter en JSON</button>
      </div>
      {#if exportStatus}<p role="status">{exportStatus}</p>{/if}
      {#if exportError}<p class="notice" role="alert">{exportError}</p>{/if}
    </article>
    <article aria-labelledby="general-help">
      <h2 id="general-help">Aide</h2>
      <button type="button" disabled={sourceBusy} onclick={openInventorySetup}>Reprendre la configuration</button>
    </article>
  </div>
{:else if category === 'notifications'}
  <SettingsNotifications />
{:else if category === 'appearance'}
<div class="settings-tabs sub-tabs" role="group" aria-label="Rubriques de l’apparence">
  {#each appearanceTabs as [id, label] (id)}
    <button type="button" aria-pressed={appearanceTab === id}
      onclick={() => selectAppearanceTab(id)}>{label}</button>
  {/each}
</div>
{#if appearanceTab === 'theme'}
<section class="inventory-detail appearance-settings" aria-labelledby="appearance-title">
  <div>
    <h2 id="appearance-title">Apparence</h2>
    <p id="appearance-description">Thème et taille du texte de la fenêtre principale.</p>
    {#if appearanceError}<p class="notice" role="status">{appearanceError}</p>{/if}
    {#if textScaleError}<p class="notice" role="status">{textScaleError}</p>{/if}
  </div>
  <div class="appearance-field">
    <label for="appearance-scheme">Thème</label>
    <select id="appearance-scheme" value={appearance} onchange={changeAppearance} aria-describedby="appearance-description">
      <option value="system">Thème du système</option>
      <option value="light">Clair</option>
      <option value="dark">Sombre</option>
    </select>
  </div>
  <div class="appearance-field text-scale">
    <label for="appearance-text-scale">Taille du texte</label>
    <div class="text-scale-control">
      <input id="appearance-text-scale" type="range"
        min={textScaleRange.min} max={textScaleRange.max} step={textScaleRange.step}
        value={textScale} aria-valuetext={`${textScale} %`}
        oninput={(event) => { textScale = event.currentTarget.valueAsNumber; }}
        onchange={(event) => changeTextScale(event.currentTarget.valueAsNumber)} />
      <span aria-hidden="true">{textScale} %</span>
    </div>
    <button type="button" disabled={textScale === textScaleRange.defaultValue}
      onclick={() => changeTextScale(textScaleRange.defaultValue)}>Rétablir 100 %</button>
  </div>
</section>
{:else}
<SidebarSettings preferences={sidebar} apply={applySidebar} />
{/if}
{:else if category === 'inventory'}
<section class="inventory-detail source-settings" aria-labelledby="inventory-source-title">
  <h2 id="inventory-source-title">Source d’inventaire</h2>
  <div>
    <input id="exclude-foundry-sacrifices" type="checkbox" checked={excludePendingSacrifices}
      onchange={changeSacrificePreference}>
    <label class="sacrifice-preference" for="exclude-foundry-sacrifices">Exclure les schémas engagés en Fonderie des sacrifices de Syndicats</label>
    {#if sacrificePreferenceError}<p class="notice" role="alert">{sacrificePreferenceError}</p>{/if}
  </div>
  {#if inventory}
    <p>{inventory.disabled ? 'Mode sans inventaire' : inventory.automatic ? 'Source automatique · Warframe API Helper de WFHelper'
      : inventory.aleca ? 'Cache local AlecaFrame' : 'Fichier JSON personnalisé'}</p>
    {#if !inventory.disabled}
      <code>{inventory.path ?? 'Chemin indisponible'}</code>
      <p role="status">{inventory.state === 'ready' ? 'Inventaire chargé' : inventory.state === 'previous' ? 'Dernier inventaire valide conservé' : 'Aucun inventaire disponible'}</p>
    {/if}
    {#if inventory.last_import}<p>Instantané du {new Date(inventory.last_import * 1000).toLocaleString('fr-FR')}</p>{/if}
    {#if inventory.warning}<p class="notice">{inventory.warning}</p>{/if}
  {/if}
  <form onsubmit={(event) => {
    event.preventDefault();
    if (!pickerOpen && !exportBusy) changeSource(path.trim().replace(/^"(.*)"$/, '$1'));
  }}>
    <label for="inventory-json-path">Chemin absolu du fichier d’inventaire</label>
    <p id="inventory-json-help">Choisis un instantané JSON compatible ou le cache local <code>lastData.dat</code> créé par AlecaFrame.</p>
    <input id="inventory-json-path" name="inventory-path" bind:value={path} required maxlength="4096" spellcheck="false"
      aria-invalid={Boolean(inventoryError)} aria-describedby={inventoryError ? 'inventory-json-help inventory-source-error' : 'inventory-json-help'}
      oninput={() => { inventoryError = ''; }} />
    <div class="source-actions">
      <button type="button" disabled={inventoryBusy || pickerOpen || exportBusy} onclick={() => browseInventory()}>Parcourir les JSON…</button>
      <button type="button" disabled={inventoryBusy || pickerOpen || exportBusy}
        onclick={() => browseInventory('pick_aleca_inventory_file')}>Choisir le cache AlecaFrame…</button>
      <button disabled={inventoryBusy || pickerOpen || exportBusy}>Charger ce fichier</button>
        {#if inventory && (!inventory.automatic || windows)}
          <button type="button" disabled={inventoryBusy || pickerOpen || exportBusy} onclick={() => changeSource(null)}>{inventory.automatic ? 'Recharger la source automatique' : 'Revenir à la source automatique'}</button>
      {/if}
    </div>
  </form>
  <p role="status">{inventoryStatus}</p>
  {#if inventoryError}<p class="notice" id="inventory-source-error" role="alert">{inventoryError}</p>{/if}
  <button type="button" disabled={inventoryBusy || pickerOpen || exportBusy} onclick={() => refreshInventorySource()}>Vérifier la source</button>
  <button type="button" disabled={inventoryBusy || pickerOpen || exportBusy || inventory?.disabled} onclick={exportInventory}>Exporter l’inventaire…</button>
  <button type="button" disabled={inventoryBusy || pickerOpen || exportBusy} onclick={openInventorySetup}>Choisir un mode d’inventaire…</button>
  <p role="status">{exportStatus}</p>
  {#if exportError}<p class="notice" role="alert">{exportError}</p>{/if}
</section>
{:else if category === 'overlay'}
<section class="inventory-detail settings-overlay" aria-labelledby="overlay-settings-title">
  <div>
    <h2 id="overlay-settings-title">Overlays</h2>
    <p>{windows ? 'Position, échelle et opacité des panneaux natifs.' : 'Les overlays natifs sont disponibles sous Windows.'}</p>
    {#if windows}
      <div class="filter-field">
        <label for="overlay-panel">Panneau</label>
        <select id="overlay-panel" value={overlayPanel} onchange={chooseOverlayPanel} disabled={layoutSaving}>
          <option value="fissures">Fissures</option>
          <option value="relics">Reliques</option>
          <option value="rivens">Rivens</option>
        </select>
      </div>
    {/if}
    {#if overlayLayout}
      <form class="overlay-layout" onsubmit={saveLayout}>
        <div class="filter-field">
          <label for="overlay-corner">Position</label>
          <select id="overlay-corner" bind:value={overlayLayout.corner} disabled={layoutSaving}>
            {#each overlayCorners as [value, label] (value)}<option {value}>{label}</option>{/each}
          </select>
        </div>
        <div class="filter-field">
          <label for="overlay-scale">Échelle</label>
          <select id="overlay-scale" bind:value={overlayLayout.percent} disabled={layoutSaving}>
            {#each scales as value (value)}<option {value}>{value} %</option>{/each}
          </select>
        </div>
        <div class="filter-field">
          <label for="overlay-opacity">Opacité · {overlayLayout.opacity} %</label>
          <input id="overlay-opacity" type="range" min="25" max="100" bind:value={overlayLayout.opacity} disabled={layoutSaving} />
        </div>
        <button disabled={!layoutDirty || layoutSaving || busy}>Enregistrer</button>
      </form>
    {/if}
    <p role="status">{layoutStatus}</p>
    {#if layoutError}<p class="notice" role="alert">{layoutError}</p>{/if}
    <p role="status">{status}</p>
    {#if error}<p class="notice" role="alert">{error}</p>{/if}
  </div>
  {#if windows}
    <button disabled={busy || layoutSaving} onclick={() => setPreview(!visible)}>
      {visible ? 'Masquer l’aperçu' : 'Aperçu Fissures'}
    </button>
  {/if}
</section>
{#if windows}<RewardCapture {onSources} />{/if}
{:else}
<section class="inventory-detail about-settings" aria-labelledby="about-title">
  <h2 id="about-title">À propos</h2>
  <dl>
    <dt>Application</dt><dd>{appManifest.productName} {versions?.application ?? appManifest.version}{versions ? '' : ' · version du manifeste'}</dd>
    {#if versions}
      <dt>Paquet Rust</dt><dd>{versions.backend}</dd>
      <dt>Runtime Tauri</dt><dd>{versions.tauri}</dd>
    {/if}
    <dt>Licence du projet</dt><dd>MIT · © 2026 WFHelper</dd>
  </dl>
  <div class="source-actions">
    <UpdateCheck />
    <button type="button" onclick={() => openAboutLink('releases')}>Voir les versions sur GitHub</button>
  </div>
  <h3>Sources et crédits</h3>
  <dl>
    {#each credits as [key, role, label] (key)}
      <dt>{role}</dt><dd><button type="button" class="about-link" onclick={() => openAboutLink(key)}
        aria-label={label + ' · ouvrir dans le navigateur'}>{label}</button></dd>
    {/each}
  </dl>
  {#if aboutError}<p class="notice" role="alert">{aboutError}</p>{/if}
  <details>
    <summary>Texte de la licence MIT</summary>
    <pre>{projectLicense}</pre>
  </details>
</section>

{/if}

<style>
  .general-settings { columns: 3 320px; column-gap: .85rem; max-width: 1320px; }
  .general-settings article { break-inside: avoid; margin-block-end: .85rem; padding: 1rem; border-radius: .75rem; border: 1px solid var(--border); background: var(--panel); }
  .general-settings h2 { margin: 0 0 .625rem; font: 600 max(12px, .95rem)/1.45 var(--electron-display); letter-spacing: .03em; }
  .general-title { display: flex; align-items: center; gap: .375rem; }
  .general-title h2 { margin: 0; }
  .general-title button { border-radius: 50%; width: 1.15rem; height: 1.15rem; line-height: 1; background: transparent; padding: 0; color: var(--muted); font-size: var(--type-small); }
  .general-settings p[hidden] { display: none; }
  .general-settings p, .general-row small { display: block; color: var(--muted); font-size: var(--type-small); overflow-wrap: anywhere; }
  .general-settings p { margin: .35rem 0; }
  .general-settings p.notice { color: var(--warning); }
  .general-row { display: flex; align-items: center; justify-content: space-between; gap: .75rem; font-size: max(12px, .875rem); padding-block: .5rem; color: var(--muted); }
  .general-row[data-setting="inventory-source"] { flex-wrap: wrap; row-gap: .2rem; }
  .general-row > div { min-width: 0; }
  .general-row > button { flex-shrink: 0; font-size: var(--type-small); }
  .source-options { display: flex; flex-wrap: wrap; gap: 1px; background: var(--border); border: 1px solid var(--border); border-radius: .4rem; overflow: hidden; margin-inline-start: auto; }
  .source-options button { flex-grow: 1; font-size: var(--type-small); padding: .25rem .5rem; border: 0; border-radius: 0; }
  .source-options button[aria-pressed=true] { color: light-dark(white, #0a0e17); background: var(--accent); font-weight: 600; }
  .source-options button:focus-visible { outline-offset: -2px; }
  .settings-tabs {
    display: flex;
    flex-wrap: wrap;
    gap: .25rem;
    margin-block: .65rem 1rem;
    border-block-end: 1px solid var(--border);
  }
  .settings-tabs button {
    border: 0;
    border-block-end: 2px solid transparent;
    border-radius: 0;
    background: transparent;
    color: var(--muted);
    padding: .5rem .85rem;
  }
  .settings-tabs button:hover { color: inherit; }
  .settings-tabs button[aria-pressed="true"] { border-color: var(--accent); color: inherit; }
  .settings-tabs button:focus-visible { outline-offset: -2px; }
  .sub-tabs { margin-block-start: 0; }
  .appearance-field { display: grid; gap: .35rem; min-width: 10rem; }
  .text-scale { inline-size: min(100%, 14rem); min-inline-size: 0; justify-items: start; }
  .text-scale-control { display: flex; align-items: center; gap: .5rem; inline-size: 100%; }
  .text-scale-control input { flex: 1; min-inline-size: 0; accent-color: var(--accent); }
  .source-settings { display: block; }
  .sacrifice-preference { display: inline-flex; align-items: center; min-block-size: 44px; cursor: pointer; }
  .source-settings form { display: grid; gap: .35rem; margin-block: .8rem; }
  .source-actions { display: flex; flex-wrap: wrap; gap: .5rem; }
  .overlay-layout { display: flex; align-items: end; flex-wrap: wrap; gap: .6rem; margin-block: .6rem; }
  .about-settings { display: block; }
  .about-settings dl { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 2fr); gap: .3rem .9rem; }
  .about-settings dt { color: var(--muted); }
  .about-settings dd { margin: 0; overflow-wrap: anywhere; }
  .about-link { display: inline-block; border: 0; padding: 0; background: transparent; color: var(--accent); text-align: start; text-decoration: underline; }
  .about-settings summary { cursor: pointer; }
  .about-settings pre { white-space: pre-wrap; overflow-wrap: anywhere; }
</style>
