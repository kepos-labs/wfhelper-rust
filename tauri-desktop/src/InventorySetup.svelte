<script>
  import { onMount, tick, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { getAppearance, getTextScale, saveAppearance, saveTextScale, textScaleRange } from './appearanceSettings.js';

  let { onComplete, onCancel } = $props();
  const windows = navigator.userAgent.includes('Windows');
  const firstRun = untrack(() => !onCancel);
  const logo = new URL('../../assets/logo.png?no-inline', import.meta.url).href;
  const themes = [['system', 'Système', ['#111827', '#f4f5f8', '#d4a843']],
    ['dark', 'Sombre', ['#0a0e17', '#1a2234', '#d4a843']],
    ['light', 'Clair', ['#f8f8fa', '#cbd0d9', '#805f1f']]];
  const steps = [['appearance', 'Apparence'], ['inventory', 'Inventaire'],
    ...(windows ? [['overlays', 'Overlays']] : []), ['finish', 'Terminer']];
  let step = $state(firstRun ? 'appearance' : 'inventory');
  let appearance = $state(getAppearance());
  let scale = $state(getTextScale());
  let preferenceError = $state('');
  let selected = $state(windows ? 'automatic' : 'json');
  let acceptedSource = $state.raw(null);
  let overlay = $state.raw(null);
  let dialog = $state();
  let heading = $state();
  let busy = $state('');
  let error = $state('');
  let helperStatus = $state.raw(null);
  let helperInstallFailed = $state(false);
  let helperFolderButton = $state();
  let waitingForInventory = $state(false);
  const canDownloadHelper = $derived(helperStatus?.available && !helperStatus.installed);
  const progress = {
    automatic: 'Activation du suivi de l’inventaire…',
    follow: 'Activation du suivi de l’inventaire…',
    json: 'Sélection et lecture de l’inventaire…',
    aleca: 'Sélection et lecture du cache AlecaFrame…',
    skip: 'Enregistrement du choix…',
    helper: 'Ouverture de la page des versions…',
    installHelper: 'Téléchargement de Warframe API Helper et vérification du fichier…',
    openHelperFolder: 'Ouverture du dossier du helper…',
    overlay: 'Enregistrement de la position de l’overlay…',
  };

  onMount(() => {
    const element = dialog;
    element.showModal();
    heading?.focus();
    if (windows) {
      invoke('api_helper_install_status').then(status => { helperStatus = status; }).catch(() => {});
    }
    return () => {
      if (element.open) element.close();
    };
  });

  async function go(next) {
    step = next;
    error = '';
    await tick();
    dialog?.scrollTo(0, 0);
    heading?.focus();
  }

  function chooseAppearance(value) {
    appearance = value;
    preferenceError = saveAppearance(value) ? '' : 'Thème appliqué pour cette session.';
  }

  function chooseScale(value) {
    scale = value;
    preferenceError = saveTextScale(value) ? '' : 'Taille appliquée pour cette session.';
  }

  function cancel(event) {
    event?.preventDefault();
    if (!busy && onCancel) {
      dialog.close();
      onCancel();
    }
  }

  async function choose(action) {
    if (busy) return;
    busy = action;
    error = '';
    try {
      if (action === 'helper') {
        await invoke('about_open_link', { key: 'helper' });
        return;
      }
      if (action === 'installHelper') {
        const status = await invoke('install_api_helper');
        if (!status?.installed) throw new Error('Le téléchargement du helper est incomplet.');
        helperStatus = status;
        helperInstallFailed = false;
        return;
      }
      if (action === 'openHelperFolder') {
        await invoke('open_api_helper_folder');
        return;
      }
      if (action === 'skip') {
        await onComplete(await invoke('set_inventory_disabled', { disabled: true }));
        return;
      }
      const picker = action === 'json' ? 'pick_inventory_file'
        : action === 'aleca' ? 'pick_aleca_inventory_file' : null;
      const path = picker ? await invoke(picker) : null;
      if (picker && !path) return;
      // Changing the source persists setup completion, even without a snapshot.
      const checkFirstExport = firstRun && action === 'automatic';
      const current = checkFirstExport ? await invoke('inventory_source') : null;
      const source = current && current.state !== 'ready' ? current : await invoke('change_inventory_source', { path });
      if (picker && source?.state !== 'ready') {
        throw new Error(action === 'aleca' ? 'Ce cache AlecaFrame n’a pas pu être chargé.'
          : 'Cet instantané n’a pas pu être chargé.');
      }
      if (checkFirstExport && source.state !== 'ready') {
        waitingForInventory = true;
        await go('inventory');
        return;
      }
      if (!firstRun || source.state !== 'ready') {
        await onComplete(source);
        return;
      }
      acceptedSource = source;
      if (!windows) {
        await go('finish');
        return;
      }
      await go('overlays');
      try { overlay = await invoke('overlay_layout', { panel: 'relics' }); }
      catch { error = 'Les réglages de l’overlay sont indisponibles pour le moment.'; }
    } catch (reason) {
      if (action === 'installHelper') {
        helperInstallFailed = true;
      }
      error = reason instanceof Error ? reason.message : String(reason);
    } finally {
      busy = '';
      if (action === 'installHelper' && helperStatus?.installed) {
        await tick();
        helperFolderButton?.focus();
      }
    }
  }

  async function saveOverlay(event) {
    event.preventDefault();
    if (busy || !overlay) return;
    busy = 'overlay';
    error = '';
    try {
      await invoke('save_overlay_layout', { panel: 'relics', layout: overlay });
      await go('finish');
    } catch (reason) { error = String(reason); }
    finally { busy = ''; }
  }
</script>

<dialog class="electron-appearance" class:first-run={firstRun} bind:this={dialog} oncancel={cancel}
  aria-labelledby="inventory-setup-title">
  {#if firstRun}
    <div class="setup-rail">
      <img src={logo} alt="WFHelper" width="56" height="56" />
      <ol aria-label="Étapes de configuration">
        {#each steps as [id, label] (id)}
          <li aria-current={step === id ? 'step' : undefined}>{label}</li>
        {/each}
      </ol>
    </div>
  {/if}
  <div class="setup-content">
  <h1 id="inventory-setup-title" tabindex="-1" bind:this={heading}>
    {step === 'appearance' ? 'Bienvenue dans WFHelper'
      : step === 'overlays' ? 'Position de l’overlay de reliques'
      : step === 'finish' ? 'Inventaire connecté' : 'Configurer l’inventaire'}
  </h1>

  {#if step === 'appearance'}
    <div class="setup-options">
      <label class="setup-scale" for="setup-scale">Taille du texte
        <input id="setup-scale" type="range" min={textScaleRange.min} max={textScaleRange.max}
          step={textScaleRange.step} value={scale} aria-valuetext={scale + ' %'}
          oninput={(event) => { scale = event.currentTarget.valueAsNumber; }}
          onchange={(event) => chooseScale(event.currentTarget.valueAsNumber)} />
        <output for="setup-scale">{scale} %</output>
      </label>
    </div>
    <fieldset class="setup-options">
      <legend>Apparence</legend>
      <div class="theme-options">
        {#each themes as [value, name, colors] (value)}
          <button type="button" aria-pressed={appearance === value} onclick={() => chooseAppearance(value)}>
            <span class="swatches" aria-hidden="true">
              {#each colors as color}<span style:background={color}></span>{/each}
            </span>
            {name}
          </button>
        {/each}
      </div>
      <p role="status">{preferenceError}</p>
    </fieldset>
    <footer>
      <button type="button" disabled={Boolean(busy)} onclick={() => choose('skip')}>Continuer sans inventaire</button>
      <button type="button" class="setup-primary" disabled={Boolean(busy)} onclick={() => go('inventory')}>Suivant</button>
    </footer>
  {:else if step === 'inventory'}
  <p>Warframe ne fournit pas d’API locale d’inventaire. Choisis la source de ton stock.</p>
  {#if waitingForInventory && selected === 'automatic'}
    <div class="setup-options waiting">
      <strong role="status">En attente de l’inventaire</strong>
      <p>Aucun relevé lisible pour le moment. Réessaie une fois le fichier <code>inventory.json</code> disponible ou importe un fichier JSON.</p>
      <button type="button" class="setup-primary" disabled={Boolean(busy)} onclick={() => choose('automatic')}>Réessayer</button>
      <button type="button" disabled={Boolean(busy)} onclick={() => choose('json')}>Choisir un fichier JSON…</button>
    </div>
  {/if}
  <fieldset class="setup-sources" disabled={Boolean(busy)}>
    <legend class="sr-only">Source de l’inventaire</legend>
    {#if windows}
      <label class="setup-source">
        <input type="radio" name="inventory-setup-source" value="automatic" bind:group={selected} />
        <span><strong>warframe-api-helper</strong> <small>Recommandé</small>
          <span>Suit le fichier <code>inventory.json</code> de Sainan. Le helper lit la mémoire du jeu et produit un relevé à chaque lancement.</span>
        </span>
      </label>
    {/if}
    <label class="setup-source">
      <input type="radio" name="inventory-setup-source" value="json" bind:group={selected} />
      <span><strong>Importer un JSON</strong><span>Charge un fichier d’inventaire enregistré sur cet appareil.</span></span>
    </label>
    <label class="setup-source">
      <input type="radio" name="inventory-setup-source" value="aleca" bind:group={selected} />
      <span><strong>Importer le cache AlecaFrame</strong><span>Suit les mises à jour du fichier local <code>lastData.dat</code>.</span></span>
    </label>
  </fieldset>

  {#if !windows}<p>La collecte directe depuis Warframe sous Linux reste indisponible.</p>{/if}
  {#if selected === 'automatic'}
    <p role="status">{#if helperStatus?.installed}
      Helper{helperStatus.version ? ' ' + helperStatus.version : ''} téléchargé.
      Ouvre son dossier et lance <code>warframe-api-helper.exe</code> pendant que Warframe est ouvert.
      Choisis ensuite {waitingForInventory ? 'Réessayer' : 'Suivre l’instantané'}. Pour obtenir un nouveau relevé, relance le helper.
    {/if}</p>
  {/if}
  <p>Monde et les offres publiques du Marché restent accessibles sans inventaire. Tu peux connecter ton stock plus tard dans Réglages.</p>
  <footer>
    {#if firstRun}<button type="button" disabled={Boolean(busy)} onclick={() => go('appearance')}>Retour</button>{/if}
    {#if onCancel}<button type="button" disabled={Boolean(busy)} onclick={cancel}>Annuler</button>{/if}
    <button type="button" disabled={Boolean(busy)} onclick={() => choose('skip')}>Continuer sans inventaire</button>
    {#if selected === 'automatic'}
      <button type="button" disabled={Boolean(busy)} onclick={() => choose('helper')}>Versions officielles du helper</button>
      {#if helperStatus?.installed}
        <button type="button" bind:this={helperFolderButton} disabled={Boolean(busy)} onclick={() => choose('openHelperFolder')}>
          Ouvrir le dossier du helper
        </button>
      {/if}
    {/if}
    {#if selected === 'automatic' && waitingForInventory}
      <button type="button" disabled={Boolean(busy)} onclick={() => choose('follow')}>Continuer avec le suivi automatique</button>
    {:else}
      <button type="button" class:setup-primary={selected !== 'automatic' || !canDownloadHelper} disabled={Boolean(busy)}
        onclick={() => choose(selected)}>
        {selected === 'automatic' ? 'Suivre l’instantané' : selected === 'json' ? 'Choisir un fichier JSON…' : 'Choisir le cache AlecaFrame…'}
      </button>
    {/if}
    {#if selected === 'automatic' && canDownloadHelper}
      <button type="button" class="setup-primary" disabled={Boolean(busy)} onclick={() => choose('installHelper')}>
        {helperInstallFailed ? 'Réessayer le téléchargement' : 'Télécharger le helper'}
      </button>
    {/if}
  </footer>
  {:else if step === 'overlays'}
    <p>Ce réglage place le panneau de reliques. Les blocs de récompenses s’alignent sur les cartes détectées à l’écran.</p>
    {#if overlay}
      <form class="setup-options" onsubmit={saveOverlay}>
        <label for="setup-overlay-corner">Position du panneau</label>
        <select id="setup-overlay-corner" value={overlay.corner} disabled={Boolean(busy)}
          onchange={(event) => { overlay = { ...overlay, corner: event.currentTarget.value }; }}>
          <option value="top-left">En haut à gauche</option>
          <option value="top-right">En haut à droite</option>
          <option value="bottom-left">En bas à gauche</option>
          <option value="bottom-right">En bas à droite</option>
        </select>
        <footer>
          <button type="button" disabled={Boolean(busy)} onclick={() => go('finish')}>Garder les réglages actuels</button>
          <button class="setup-primary" disabled={Boolean(busy)}>Enregistrer et continuer</button>
        </footer>
      </form>
    {:else}
      <footer><button type="button" disabled={Boolean(busy)} onclick={() => go('finish')}>Continuer</button></footer>
    {/if}
  {:else}
    <p>L’inventaire est chargé. Tu peux modifier sa source et les overlays dans Réglages.</p>
    <footer><button type="button" class="setup-primary" onclick={() => onComplete(acceptedSource)}>Terminer</button></footer>
  {/if}
  <p role="status">{progress[busy] ?? ''}</p>
  {#if error}<p class="notice" role="alert">{error}</p>{/if}
  </div>
</dialog>

<style>
  dialog {
    inline-size: min(49rem, calc(100% - 2rem));
    max-block-size: calc(100% - 2rem);
    padding: 0;
    overflow: auto;
    color: inherit;
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 10px;
  }
  dialog:modal { overscroll-behavior: contain; }
  .first-run::backdrop { background: light-dark(#f8f8fa, #0a0e17); }
  dialog::backdrop { background: rgb(0 0 0 / 55%); overflow: hidden; overscroll-behavior: contain; }
  .first-run { inline-size: min(72rem, calc(100% - 2rem)); }
  .first-run[open] { display: grid; grid-template-columns: minmax(9rem, 12.65rem) minmax(0, 1fr); min-block-size: min(35rem, 80dvh); }
  .setup-rail { padding: 1.75rem 1rem; border-inline-end: 1px solid var(--border); background: linear-gradient(var(--sidebar), var(--control)); }
  .setup-rail img { display: block; margin-inline: auto; object-fit: contain; }
  .setup-rail ol { list-style: none; padding: 0; margin: 1.6rem 0 0; display: grid; gap: .8rem; color: var(--muted); }
  .setup-rail li::before { content: ''; display: inline-block; inline-size: .5rem; block-size: .5rem; margin-inline-end: .5rem; background: currentColor; border-radius: 50%; }
  .setup-rail li[aria-current="step"] { color: var(--accent); font-weight: 700; }
  .setup-content { padding: clamp(1rem, 3vw, 1.7rem); overflow-wrap: anywhere; }
  .setup-content h1 { font-size: 1.65rem; }
  .setup-sources { display: grid; gap: .5rem; border: 0; padding: 0; margin: 1rem 0 .75rem; min-inline-size: 0; }
  .setup-source { display: flex; align-items: flex-start; gap: .6rem; padding: .7rem .85rem; border: 1px solid var(--border); border-radius: .62rem; cursor: pointer; background: var(--control); }
  .setup-source:has(input:checked) { border-color: var(--accent); background: var(--nav-selected); }
  .setup-source input { accent-color: var(--accent); }
  .setup-source strong { font-family: var(--electron-display); font-size: 1.1rem; }
  .setup-source small { color: var(--accent); font-weight: 700; }
  .setup-source span span { display: block; color: var(--muted); }
  .setup-options { border: 1px solid var(--border); border-radius: .62rem; margin: 1rem 0; padding: .85rem; min-inline-size: 0; background: var(--control); }
  .waiting { border-color: var(--accent); background: color-mix(in srgb, var(--accent) 10%, var(--panel)); }
  .waiting strong { color: var(--accent); font-family: var(--electron-display); text-transform: uppercase; }
  .theme-options { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 7rem), 1fr)); gap: .5rem; }
  .swatches { display: flex; gap: .3rem; justify-content: center; margin-bottom: .35rem; }
  .swatches span { display: block; inline-size: .9rem; block-size: .9rem; border: 1px solid var(--border); border-radius: .2rem; }
  .setup-scale {
    display: grid;
    grid-template-columns: minmax(0, 1fr) max-content;
    align-items: center;
    gap: .45rem .8rem;
    font-weight: 600;
  }
  .setup-scale input { grid-column: 1; inline-size: 100%; margin: 0; accent-color: var(--accent); }
  .setup-scale output { color: var(--muted); font-variant-numeric: tabular-nums; }
  .setup-primary { background: var(--selected); color: var(--selected-text); border-color: var(--accent); }
  footer { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: .5rem; margin-block-start: .85rem; padding-block-start: .85rem; border-block-start: 1px solid var(--border); }
  [role="status"]:empty { margin: 0; }
  @media (max-width: 700px) {
    .first-run[open] { display: block; min-block-size: 0; }
    .setup-rail { border-inline-end: 0; border-block-end: 1px solid var(--border); padding-block: .6rem; }
    .setup-rail img { display: none; }
    .setup-rail ol { display: flex; flex-wrap: wrap; margin: 0; gap: .35rem .7rem; }
  }
</style>
