<script>
  import { invoke } from '@tauri-apps/api/core';
  import { onDestroy, onMount } from 'svelte';
  import { rewardLanguage } from './itemLanguage.js';
  import { readOverlayDetection, saveOverlayDetection } from './overlayDetection.js';

  let { onSources, children } = $props();
  let showHelp = $state(false);
  let detection = $state(readOverlayDetection());
  let draftScale = $derived(detection.scale);
  let storageError = $state(false);
  let scaleBusy = $state(false);
  let scaleError = $state('');
  let count = $state(4);
  let language = $state('');
  const priority = rewardLanguage();
  let slots = $state(null);
  let busy = $state(false);
  let error = $state('');
  let visible = $state(false);
  let previewBusy = $state(false);
  let pickerPreview = $state(false);
  let quoteBusy = $state(false);
  const price = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 1 });
  let destroyed = false;
  let live = $state(false);
  let liveBusy = $state(false);
  let liveError = $state('');
  let liveStatus = $state(null);
  const outcomes = {
    waiting: 'En attente de la sélection des reliques ou des récompenses',
    'capture-unavailable': 'Capture de Warframe indisponible',
    unrecognized: 'Cartes non reconnues ou disposition ambiguë',
    expired: 'Écran fermé, premier plan perdu ou délai dépassé',
    'display-failed': 'Panneau natif indisponible',
    displayed: 'Panneau affiché',
    'journal-unavailable': 'Lecture du journal interrompue',
    'picker-unavailable': 'Aucune relique reconnue dans l’inventaire connecté',
  };

  onMount(() => {
    const refresh = () => {
      if (!liveBusy) void Promise.all([invoke('reward_live_active'), invoke('reward_live_status')]).then(([active, status]) => {
        if (!destroyed && !liveBusy) {
          live = active;
          if (active === detection.autoTrigger) liveError = '';
          liveStatus = status;
        }
      }).catch(() => {});
    };
    refresh();
    const timer = setInterval(refresh, 2000);
    return () => clearInterval(timer);
  });

  function persist(settings) {
    storageError = !saveOverlayDetection(settings);
    if (!storageError) detection = settings;
    return !storageError;
  }

  async function applyTracking() {
    liveBusy = true;
    liveError = '';
    try {
      if (detection.autoTrigger) await invoke('reward_ocr_priority', { language: priority });
      await invoke('set_reward_live', { enabled: detection.autoTrigger });
      live = await invoke('reward_live_active');
      liveStatus = null;
    } catch (reason) {
      liveError = String(reason);
    } finally {
      liveBusy = false;
    }
  }

  async function applyScale() {
    scaleBusy = true;
    scaleError = '';
    try {
      await invoke('set_reward_scale', { percent: detection.autoScale ? null : detection.scale });
    } catch (reason) {
      scaleError = String(reason);
    } finally { scaleBusy = false; }
  }

  function changeDetection(key, input) {
    const value = input.type === 'checkbox' ? input.checked : input.valueAsNumber;
    if (!persist({ ...detection, [key]: value })) {
      if (key === 'scale') {
        draftScale = detection.scale;
        input.value = String(detection.scale);
      }
      else input.checked = detection[key];
      return;
    }
    if (key === 'autoTrigger') void applyTracking();
    else void applyScale();
  }

  onDestroy(() => {
    destroyed = true;
    if (visible) void invoke('reward_capture_preview', { slots: null }).catch(() => {});
    if (pickerPreview) void invoke('preview_live_relic_picker', { show: false }).catch(() => {});
  });

  async function togglePickerPreview() {
    const show = !pickerPreview;
    previewBusy = true;
    error = '';
    try {
      await invoke('preview_live_relic_picker', { show });
      if (destroyed && show) await invoke('preview_live_relic_picker', { show: false });
      else pickerPreview = show;
    } catch (reason) {
      if (!destroyed) error = String(reason);
    } finally { previewBusy = false; }
  }

  async function togglePreview() {
    const show = !visible;
    previewBusy = true;
    error = '';
    try {
      await invoke('reward_capture_preview', { slots: show ? slots : null });
      if (destroyed && show) await invoke('reward_capture_preview', { slots: null });
      else visible = show;
    } catch (reason) {
      if (!destroyed) error = String(reason);
    } finally {
      previewBusy = false;
    }
  }

  async function scanFile(event) {
    const input = event.currentTarget;
    const file = input.files?.[0];
    input.value = '';
    if (!file || busy || visible || previewBusy || quoteBusy) return;
    if (file.size > 20 * 1024 * 1024) {
      error = 'Capture trop volumineuse (maximum 20 Mio).';
      return;
    }
    busy = true;
    error = '';
    try {
      const headers = { 'x-reward-count': String(count) };
      if (language) headers['x-reward-language'] = language;
      slots = await invoke('scan_reward_image', await file.arrayBuffer(), { headers });
    } catch (reason) {
      error = String(reason);
    } finally {
      busy = false;
    }
  }

  async function quoteSlots() {
    quoteBusy = true;
    error = '';
    try {
      slots = await invoke('quote_reward_capture', { slots });
    } catch (reason) {
      error = String(reason);
    } finally {
      quoteBusy = false;
    }
  }
</script>

<article>
  <h2>Overlays en jeu</h2>
  <p id="reward-live-help">Le suivi utilise le journal local de Warframe pour le choix des reliques et les récompenses.</p>
  <p role="status">{liveBusy ? 'Mise à jour de l’overlay…' : live ? 'Suivi actif' : detection.autoTrigger ? 'En attente de Warframe' : 'Suivi désactivé'}</p>
  {#if live && liveStatus}
    <p role="status">{outcomes[liveStatus.outcome]}{liveStatus.trigger === 'shortcut' ? ' · Raccourci' : liveStatus.trigger === 'journal' ? ' · Journal' : ''}{liveStatus.elapsed_ms !== null ? ' · ' + liveStatus.elapsed_ms + ' ms depuis la détection' : ''}</p>
  {/if}
  {#if liveError}<p class="notice" role="alert">{liveError}</p>{/if}
  {#if live !== detection.autoTrigger && !liveBusy}
    <button type="button" onclick={applyTracking}>Réessayer</button>
  {/if}
  <div class="actions">
    <button type="button" disabled={previewBusy || visible} aria-pressed={pickerPreview} onclick={togglePickerPreview}>
      {pickerPreview ? 'Masquer l’aperçu du choix des reliques' : 'Aperçu du choix des reliques'}
    </button>
    {@render children?.()}
  </div>
</article>
<article class="detection">
  <h2>Détection
    <button class="info" type="button" aria-controls="detection-help" aria-expanded={showHelp}
      aria-label="Conditions de détection" onclick={() => showHelp = !showHelp}>i</button>
  </h2>
  <p>Quand ouvrir les overlays et comment lire l’écran de jeu.</p>
  <p id="detection-help" hidden={!showHelp}>Garde Warframe au premier plan pendant le choix. Une récompense ambiguë peut rester vide. L’aperçu du choix des reliques utilise ton inventaire.</p>
  <label class="row" data-setting="auto-trigger">
    <span>Détecter automatiquement les écrans de sélection et de récompenses</span>
    <input type="checkbox" checked={detection.autoTrigger} disabled={liveBusy} aria-describedby="reward-live-help"
      onchange={event => changeDetection('autoTrigger', event.currentTarget)} />
  </label>
  <label class="row" data-setting="warframe-ui-scale-auto">
    <span>Détecter automatiquement l’échelle de l’interface</span>
    <input type="checkbox" checked={detection.autoScale} disabled={scaleBusy}
      onchange={event => changeDetection('autoScale', event.currentTarget)} />
  </label>
  {#if !detection.autoScale}
    <div class="row" data-setting="warframe-ui-scale">
      <label for="warframe-ui-scale">Échelle de l’interface</label>
      <span class="scale">
        <input id="warframe-ui-scale" type="range" min="50" max="100" step="1" value={detection.scale}
          disabled={scaleBusy} oninput={event => draftScale = event.currentTarget.valueAsNumber}
          onchange={event => changeDetection('scale', event.currentTarget)} />
        <output for="warframe-ui-scale">{draftScale} %</output>
      </span>
    </div>
  {/if}
  {#if storageError}<p role="alert" class="notice">Impossible d’enregistrer la détection.</p>{/if}
  {#if scaleError}
    <p role="alert" class="notice">{scaleError}</p>
    <button type="button" disabled={scaleBusy} onclick={applyScale}>Réessayer l’échelle</button>
  {/if}
</article>
<article>
  <h2>Raccourcis</h2>
  <div class="row"><span>Lire les récompenses</span><kbd>Ctrl + Alt + R</kbd></div>
  <p>Disponible quand le suivi est actif et que Warframe est au premier plan, si le raccourci est libre.</p>
</article>
<article aria-labelledby="reward-capture-title">
  <h2 id="reward-capture-title">Capture de fin de fissure</h2>
  <p id="reward-capture-help">Choisis une image PNG, JPEG ou BMP de la fenêtre complète de Warframe sur l’écran des récompenses.</p>
  <form onsubmit={(event) => event.preventDefault()}>
    <label for="reward-cards">Nombre de cartes visibles</label>
    <select id="reward-cards" bind:value={count} disabled={busy}>
      {#each [1, 2, 3, 4] as value}<option {value}>{value}</option>{/each}
    </select>
    <label for="reward-capture-language">Langue du texte de la capture</label>
    <select id="reward-capture-language" bind:value={language} disabled={busy}>
      <option value="">{priority ? 'Automatique · priorité ' + (priority === 'fr-FR' ? 'français' : 'anglais') : 'Automatique'}</option>
      <option value="fr-FR">Français</option>
      <option value="en-US">Anglais</option>
    </select>
    <label for="reward-capture-file">Choisir une capture</label>
    <input id="reward-capture-file" type="file" accept=".png,.jpg,.jpeg,.bmp"
      onchange={scanFile} disabled={busy || visible || previewBusy || quoteBusy}
      aria-describedby="reward-capture-help">
    {#if busy}<span role="status">Lecture en cours…</span>{/if}
  </form>
  {#if error}<p class="notice" role="alert">{error}</p>{/if}
  {#if slots}
    <ol aria-label="Récompenses de gauche à droite">
      {#each slots as slot}
        <li>
          <strong>{slot.name ?? 'Récompense non identifiée'}</strong>
          {#if !slot.name && slot.text}<span> · Texte lu : {slot.text}</span>{/if}
          {#if slot.ducats !== null}<span> · {slot.ducats} ducats</span>{/if}
          {#if slot.platinum !== null}<span> · ≈ {price.format(slot.platinum)} p</span>{/if}
          {#if slot.part_progress && slot.set_progress}
            <span> · Pièce {slot.part_progress.join('/')} · Ensemble {slot.set_progress.join('/')}</span>
          {:else if slot.name}
            <span> · {slot.owned === true ? 'En stock' : slot.owned === false ? 'Hors stock' : 'Stock inconnu'}</span>
          {/if}
          {#if slot.item_id && slot.name && onSources}
            <button type="button" aria-label={'Sources de butin · ' + slot.name}
              onclick={() => onSources({ id: slot.item_id, name: slot.name })}>Sources de butin</button>
          {/if}
        </li>
      {/each}
    </ol>
    {#if slots.some(slot => slot.item_id)}
      <button type="button" disabled={busy || previewBusy || visible || quoteBusy} onclick={quoteSlots}>
        {quoteBusy ? 'Consultation des prix…' : 'Consulter les prix des récompenses'}
      </button>
    {/if}
    {#if slots.some(slot => slot.name)}
      <button type="button" disabled={busy || previewBusy || quoteBusy || pickerPreview} aria-pressed={visible} onclick={togglePreview}>
        {visible ? 'Masquer l’aperçu' : 'Afficher l’aperçu des récompenses'}
      </button>
    {/if}
  {/if}
</article>

<style>
  input[type=checkbox] { width: 18px; height: 18px; margin: 0; cursor: pointer; accent-color: var(--accent); }
  .scale { display: flex; gap: .6rem; width: 12rem; align-items: center; }
  .scale input { padding: 0; accent-color: var(--accent); min-width: 0; flex: 1; }
  output { min-width: 3.7rem; text-align: right; font-size: var(--type-small); font-variant-numeric: tabular-nums; }
  .info { width: 1.15rem; height: 1.15rem; margin-inline-start: .25rem; padding: 0; border-radius: 50%; color: var(--accent); background: transparent; border: 1px solid currentColor; line-height: 1; }
  #detection-help { padding-inline-start: .55rem; border-inline-start: 2px solid var(--accent); }
  .actions { display: flex; flex-wrap: wrap; gap: .5rem; margin-top: .65rem; }
  kbd { border: 1px solid var(--border); border-radius: .42rem; padding: .3rem .6rem; font-size: var(--type-small); white-space: nowrap; }
  form { display: grid; grid-template-columns: minmax(0, 1fr); gap: .35rem; }
  form label { margin-top: .35rem; font-size: max(.875rem,14px); color: var(--muted); }
  input[type=file], form select { max-width: 100%; }
  ol { padding-inline-start: 1.3rem; }
  li { margin-block: .4rem; }
  ol ~ button { margin-top: .4rem; }
</style>
