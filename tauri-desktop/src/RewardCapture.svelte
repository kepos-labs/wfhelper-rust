<script>
  import { invoke } from '@tauri-apps/api/core';
  import { onDestroy, onMount } from 'svelte';
  import { rewardLanguage } from './itemLanguage.js';

  let { onSources } = $props();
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
          liveStatus = status;
        }
      }).catch(() => {});
    };
    refresh();
    const timer = setInterval(refresh, 2000);
    return () => clearInterval(timer);
  });

  async function toggleLive() {
    liveBusy = true;
    liveError = '';
    try {
      if (!live) await invoke('reward_ocr_priority', { language: priority });
      await invoke('set_reward_live', { enabled: !live });
      live = await invoke('reward_live_active');
    } catch (reason) {
      liveError = String(reason);
    } finally {
      liveBusy = false;
    }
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

<section class="inventory-detail" aria-labelledby="reward-capture-title">
  <h2 id="reward-capture-title">Capture de fin de fissure</h2>
  <p id="reward-live-help">Pour cette session, suis le journal local de Warframe pour le choix des reliques et les récompenses. Sur l’écran des récompenses, Ctrl + Alt + R déclenche aussi une lecture manuelle si le jeu est au premier plan.</p>
  <button type="button" disabled={liveBusy} aria-describedby="reward-live-help" onclick={toggleLive}>
    {live ? 'Arrêter l’overlay en mission' : 'Activer l’overlay en mission'}
  </button>
  <button type="button" disabled={previewBusy || visible} aria-pressed={pickerPreview} onclick={togglePickerPreview}>
    {pickerPreview ? 'Masquer l’aperçu du choix des reliques' : 'Aperçu du choix des reliques'}
  </button>
  <p role="status">{liveBusy ? 'Mise à jour de l’overlay…' : live ? 'Suivi actif' : 'Suivi désactivé'}</p>
  {#if liveStatus}
    <p role="status">{outcomes[liveStatus.outcome]}{liveStatus.trigger === 'shortcut' ? ' · Raccourci' : liveStatus.trigger === 'journal' ? ' · Journal' : ''}{liveStatus.elapsed_ms !== null ? ' · ' + liveStatus.elapsed_ms + ' ms depuis la détection' : ''}</p>
  {/if}
  {#if liveError}<p class="notice" role="alert">{liveError}</p>{/if}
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
</section>
