<script>
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { searchFocusEnabled, saveSearchFocus } from './searchFocus.js';

  let { diagnostics = false } = $props();
  let focus = $state(searchFocusEnabled());
  let capture = $state(false);
  let busy = $state(false);
  let error = $state('');
  function changeFocus(input) {
    try {
      saveSearchFocus(input.checked);
      focus = input.checked;
      error = '';
    } catch {
      input.checked = focus;
      error = 'Impossible d’enregistrer la préférence de recherche.';
    }
  }
  async function check(enabled = null) {
    if (busy) return;
    busy = true;
    try {
      capture = await invoke('reward_diagnostics', { enabled });
      if (enabled !== null) error = '';
    } catch (reason) { error = String(reason); }
    finally { busy = false; }
  }
  async function openFolder(captures) {
    error = '';
    try { await invoke('open_reward_folder', { captures }); }
    catch (reason) { error = String(reason); }
  }
  onMount(() => {
    if (!diagnostics) return;
    void check();
    const timer = setInterval(() => { if (capture) void check(); }, 2000);
    return () => clearInterval(timer);
  });
</script>

<article>
  {#if diagnostics}
    <h2>Diagnostic de la reconnaissance</h2>
    <p>Enregistre localement jusqu’à cinq images de la fenêtre de jeu pendant cette session. Elles peuvent contenir des noms de joueurs. Aucun envoi automatique.</p>
    <label>Enregistrer les prochaines captures OCR
      <input type="checkbox" checked={capture} disabled={busy} onchange={event => {
        const input = event.currentTarget;
        const enabled = input.checked;
        input.checked = capture;
        void check(enabled);
      }} />
    </label>
    <div>
      <button onclick={() => openFolder(true)}>Ouvrir les captures</button>
      <button onclick={() => openFolder(false)}>Ouvrir les journaux</button>
    </div>
  {:else}
    <h2>Comportement</h2>
    <label>Placer le curseur dans la recherche à l’ouverture d’un onglet
      <input type="checkbox" checked={focus} onchange={event => changeFocus(event.currentTarget)} />
    </label>
  {/if}
  {#if error}<p role="alert">{error}</p>{/if}
</article>

<style>
  article { break-inside: avoid; margin-block-end: .85rem; padding: 17px; border-radius: 13px; border: 1px solid var(--border); background: var(--panel); max-width: 46rem; }
  h2 { margin: 0 0 .625rem; font: 600 max(16px, 1rem)/1.45 var(--electron-display); }
  label, div { display: flex; align-items: center; gap: .6rem; }
  label { justify-content: space-between; min-height: 35px; cursor: pointer; font-size: max(.9rem, 14px); }
  input { flex: none; width: 18px; height: 18px; accent-color: var(--accent); margin: 0; }
  div { flex-wrap: wrap; margin-top: .6rem; }
  p { color: var(--muted); line-height: 1.45; }
  p[role=alert] { color: var(--warning); }
</style>
