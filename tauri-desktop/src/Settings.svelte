<script>
  import { inventoryFreshness, inventoryOrigin } from './inventoryFreshness.js';
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import SettingsAppearance from './SettingsAppearance.svelte';
  import SettingsOverlays from './SettingsOverlays.svelte';
  import SettingsBehavior from './SettingsBehavior.svelte';
  import SettingsItems from './SettingsItems.svelte';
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

  let { data, refresh, openInventorySetup, sidebar, applySidebar, onSources, inventoryFileChanges, onLanguageChange, catalogStatus,
    focusSource = $bindable(false), statusTime = Date.now(), onInventorySource = () => {} } = $props();
  const categories = [['general', 'Général'], ['notifications', 'Notifications'], ['inventory', 'Inventaire et Maîtrise'], ['overlay', 'Overlays'],
    ['appearance', 'Apparence'], ['about', 'À propos']];
  const categoryKey = 'wfhelper-rust:settings-category';
  let category = $state(readTab(categoryKey, categories));
  let visible = $state(false);
  let busy = $state(false);
  let error = $state('');
  let status = $state('');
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
  const layoutDirty = $derived(overlayLayout?.corner !== savedLayout?.corner
    || overlayLayout?.percent !== savedLayout?.percent || overlayLayout?.opacity !== savedLayout?.opacity);
  let inventory = $state.raw(null);
  let helper = $state.raw(null);
  let sourceHeading = $state(null);
  const freshness = $derived(inventoryFreshness(inventory, statusTime));

  $effect(() => {
    if (!focusSource) return;
    focusSource = false;
    untrack(() => selectCategory('general'));
    tick().then(() => {
      sourceHeading?.focus({ preventScroll: true });
      sourceHeading?.scrollIntoView({ block: 'center' });
    });
  });

  function acceptSource(source) {
    inventory = source;
    onInventorySource(source);
  }

  async function checkHelper() {
    if (!windows) return;
    try { helper = await invoke('api_helper_install_status'); }
    catch { helper = null; }
  }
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
      acceptSource(await invoke('set_inventory_disabled', { disabled: true }));
      path = '';
    } catch (reason) {
      inventoryError = String(reason);
    } finally { inventoryBusy = false; }
  }
  let versions = $state(null);
  let aboutError = $state('');
  const credits = [
    ['project', 'Code source de WFHelper Rust', 'Kêpos Labs · GitHub'],
    ['upstream', 'Projet d’origine', 'WFHelper v2.1.1 · GitHub'],
    ['items', 'Catalogue des objets et des reliques', 'WFCD Warframe Items'],
    ['drops', 'Tables de butin', 'WFCD Warframe Drop Data'],
    ['world', 'État du monde', 'WFCD Warframe Worldstate Data'],
    ['browse', 'Données du jeu et icônes', 'Browse.wf · Public Export Plus'],
    ['market', 'Annonces du marché', 'warframe.market'],
    ['helper', 'Instantanés d’inventaire', 'Sainan · warframe-api-helper'],
    ['feedback', 'Aide et signalement', 'Issues GitHub'],
    ['discord', 'Communauté WFHelper', 'Discord'],
    ['patreon', 'Soutenir le projet d’origine', 'Patreon'],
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

  onMount(() => {
    invoke('about_versions').then((value) => { if (!destroyed) versions = value; }).catch(() => {});
    if (windows) void loadOverlayLayout(overlayPanel);
    void checkHelper();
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
    if (clearFeedback) void checkHelper();
    try { acceptSource(await invoke('inventory_source')); }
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
      acceptSource(await invoke('change_inventory_source', { path: value }));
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
        acceptSource(saved.source);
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

<header><h1>Réglages</h1><small>Les modifications s’appliquent automatiquement.</small></header>
<div class="settings-tabs" role="group" aria-label="Rubriques des réglages">
  {#each categories as [id, label] (id)}
    <button type="button" data-settings-category={id} aria-pressed={category === id} onclick={() => selectCategory(id)}>{label}</button>
  {/each}
</div>

{#if category === 'general'}
  <div class="general-settings" data-settings-panel="general">
    <article aria-labelledby="general-language">
      <h2 id="general-language">Langue</h2>
      <div class="general-row">Interface <span>Français</span></div>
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
    <SettingsBehavior />
    <article aria-labelledby="general-inventory">
      <div class="general-title">
        <h2 id="general-inventory" bind:this={sourceHeading} tabindex="-1">Inventaire</h2>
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
      {#if inventory && !inventory.disabled}
        <div class="source-check" data-setting="inventory-freshness">
          <div class="general-row">
            <div><strong>{freshness.label}</strong>
              {#if freshness.date}<small>{freshness.date} · {inventoryOrigin(inventory)}</small>{/if}
            </div>
            <button type="button" disabled={sourceBusy} onclick={() => refreshInventorySource()}>Vérifier</button>
          </div>
          {#if windows && inventory.automatic}
            <p>{helper?.installed ? 'Helper Rust ' + helper.version + ' vérifié'
              : helper?.available ? 'Helper Rust absent ou non vérifié'
              : helper ? 'Helper indisponible sur cette plateforme' : 'État du helper inconnu'}</p>
            <p>Le suivi relit le fichier quand il change. Vérifier la source ne lance pas le helper.</p>
          {/if}
        </div>
      {/if}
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
  <h2 class="advanced-title">Avancé</h2>
  {#if windows}<SettingsBehavior diagnostics />{/if}
  <details class="advanced-source">
    <summary>Source d’inventaire et imports avancés</summary>
    <section class="inventory-detail source-settings" aria-labelledby="inventory-source-title">
  <h2 id="inventory-source-title">Source d’inventaire</h2>
  {#if inventory}
    <p>{inventory.disabled ? 'Mode sans inventaire' : inventory.automatic ? 'Source automatique · Warframe API Helper de WFHelper'
      : inventory.aleca ? 'Cache local AlecaFrame' : 'Fichier JSON personnalisé'}</p>
    {#if !inventory.disabled}
      <code>{inventory.path ?? 'Chemin indisponible'}</code>
      {#if inventory.accepted_path && inventory.accepted_path !== inventory.path}
        <p>Dernier fichier valide</p><code>{inventory.accepted_path}</code>
      {/if}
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
  </details>
{:else if category === 'notifications'}
  <SettingsNotifications />
{:else if category === 'appearance'}
  <SettingsAppearance {sidebar} {applySidebar} onOverlays={() => selectCategory('overlay')} />
{:else if category === 'inventory'}
  <SettingsItems />
{:else if category === 'overlay'}
  <SettingsOverlays {windows} {overlayPanel} {chooseOverlayPanel} {layoutSaving} bind:overlayLayout
    {saveLayout} {overlayCorners} {layoutDirty} {busy} {layoutStatus} {layoutError} {status} {error}
    {setPreview} {visible} {onSources} />
{:else}
<div class="general-settings about-settings" data-settings-panel="about">
  <article aria-labelledby="about-title">
    <div class="about-heading">
      <h2 id="about-title">{appManifest.productName}</h2>
      <strong>v{versions?.application ?? appManifest.version}</strong>
    </div>
    <p>Compagnon non officiel pour Warframe, adapté de WFHelper 2.1.1.</p>
    <dl>
      {#each credits as [key, role, label] (key)}
        <div data-credit={key}>
          <dt>{role}</dt>
          <dd><button type="button" class="about-link" onclick={() => openAboutLink(key)}
            aria-label={label + ' · ouvrir dans le navigateur'}>{label}</button></dd>
        </div>
      {/each}
    </dl>
    <p>Warframe et les visuels du jeu appartiennent à Digital Extremes. Ce projet indépendant n’est pas affilié à Digital Extremes.</p>
  </article>
  <article>
    <h2>Versions et mises à jour</h2>
    <dl>
      {#if versions}
        <div><dt>Paquet Rust</dt><dd>{versions.backend}</dd></div>
        <div><dt>Runtime Tauri</dt><dd>{versions.tauri}</dd></div>
      {/if}
      <div><dt>Catalogue des reliques</dt><dd>{catalogStatus?.etag ? 'WFCD ' + catalogStatus.wfcd : 'Intégré'}</dd></div>
    </dl>
    <div class="source-actions">
      <UpdateCheck />
      <button type="button" onclick={() => openAboutLink('releases')}>Voir les versions sur GitHub</button>
    </div>
  </article>
  <article>
    <h2>Licence</h2>
    <details>
      <summary>MIT · © 2026 WFHelper</summary>
      <pre>{projectLicense}</pre>
    </details>
  </article>
</div>
{#if aboutError}<p class="notice" role="alert">{aboutError}</p>{/if}

{/if}

<style>
  .source-check { border-block: 1px solid var(--border); padding-block-end: .4rem; }
  .source-check strong { color: var(--text); }
  .source-check p { margin: .2rem 0; }
  .general-settings { columns: 3 400px; column-gap: .85rem; max-width: 1320px; }
  .general-settings article { break-inside: avoid; margin-block-end: .85rem; padding: 17px; border-radius: 13px; border: 1px solid var(--border); background: var(--panel); }
  .general-settings h2 { margin: 0 0 .625rem; font: 600 max(16px, 1rem)/1.45 var(--electron-display); letter-spacing: .03em; }
  .general-title { display: flex; align-items: center; gap: .375rem; }
  .general-title h2 { margin: 0; }
  .general-title button { border-radius: 50%; width: 1.15rem; height: 1.15rem; line-height: 1; background: transparent; padding: 0; color: var(--muted); font-size: var(--type-small); }
  .general-settings p[hidden] { display: none; }
  .general-settings p, .general-row small { display: block; color: var(--muted); font-size: var(--type-small); overflow-wrap: anywhere; }
  .general-settings p { margin: .35rem 0; }
  .general-settings p.notice { color: var(--warning); }
  .general-row { display: flex; align-items: center; justify-content: space-between; gap: .75rem; font-size: max(14px, .9rem); padding-block: .5rem; color: var(--muted); }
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
    border-block-end: 3px solid transparent;
    border-radius: 0;
    background: transparent;
    color: var(--muted);
    padding: .65rem 1rem;
  }
  .settings-tabs button:hover { color: inherit; }
  .settings-tabs button[aria-pressed="true"] { border-color: currentColor; color: inherit; }
  .settings-tabs button:focus-visible { outline-offset: -2px; }
  .source-settings { display: block; }
  header:has(small) { align-items: center; flex-wrap: wrap; gap: .5rem; }
  header:has(small) h1 { margin-block: 0; }
  header small { color: var(--muted); }

  .advanced-source summary { cursor: pointer; padding: .6rem 0; }

  .source-settings form { display: grid; gap: .35rem; margin-block: .8rem; }
  .source-actions { display: flex; flex-wrap: wrap; gap: .5rem; }

  .advanced-title { color: var(--muted); text-transform: uppercase; font: 700 .9rem var(--electron-display); letter-spacing: .08em; }
  .about-heading, .about-settings dl div { display: flex; justify-content: space-between; align-items: baseline; gap: .15rem .7rem; flex-wrap: wrap; }
  .about-heading strong { padding: .15rem .5rem; border-radius: .35rem; background: var(--border); }
  .about-settings dl div { padding: .35rem .45rem; margin-inline: -.45rem; border-radius: .4rem; }
  .about-settings dl div:hover { background: color-mix(in srgb, var(--muted) 10%, transparent); }
  .about-settings dt { color: var(--muted); }
  .about-settings dd { margin: 0 0 0 auto; overflow-wrap: anywhere; }
  .about-link { display: inline-block; border: 0; padding: 0; background: transparent; color: var(--accent); text-align: start; text-decoration: underline; }
  .about-settings summary { cursor: pointer; }
  .about-settings pre { white-space: pre-wrap; overflow-wrap: anywhere; }
</style>
