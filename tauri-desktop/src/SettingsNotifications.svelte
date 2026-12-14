<script>
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import WorldAlerts from './WorldAlerts.svelte';
  import { readArbitrationPreferences } from './arbitrationFilters.js';

  let reminders = $state.raw(null);
  let busy = $state(false);
  let issue = $state('');
  let showHelp = $state(false);

  async function configure(changes = {}) {
    if (busy) return;
    busy = true;
    issue = '';
    try {
      reminders = await invoke('arbitration_reminders', changes);
    } catch (reason) {
      issue = String(reason);
    } finally {
      busy = false;
    }
  }

  function changeLead(input) {
    const value = input.valueAsNumber;
    input.value = String(reminders.leadMinutes);
    if (Number.isInteger(value) && value >= 1 && value <= 120 && value !== reminders.leadMinutes) {
      void configure({ leadMinutes: value });
    }
  }

  function changeFavorites(input) {
    const favoriteEnabled = input.checked;
    input.checked = reminders.favoriteEnabled;
    if (!favoriteEnabled) return configure({ favoriteEnabled });
    try {
      const saved = JSON.parse(localStorage.getItem('wfhelper-rust:arbitrations-v2') ?? 'null');
      const { favorites } = readArbitrationPreferences(saved);
      if (!favorites.length) {
        issue = 'Ajoute un nœud aux favoris dans Monde → Arbitrages pour activer ces rappels.';
        return;
      }
      return configure({ favoriteEnabled, favoriteNodes: favorites });
    } catch {
      issue = 'Les favoris d’arbitrage sont indisponibles.';
    }
  }

  onMount(() => { void configure(); });
</script>

<div class="settings-masonry" data-settings-panel="notifications">
  <article aria-labelledby="desktop-notifications">
    <h3 id="desktop-notifications">Notifications système</h3>
    {#if reminders}
      <label data-setting="arbitration-system">
        <span>Arbitrages
          <small>Les rappels programmés restent enregistrés pendant la suspension.</small>
        </span>
        <input type="checkbox" checked={reminders.systemEnabled} disabled={busy}
          onchange={(event) => {
            const input = event.currentTarget;
            const systemEnabled = input.checked;
            input.checked = reminders.systemEnabled;
            void configure({ systemEnabled });
          }}>
      </label>
      <label data-setting="arbitration-favorites">
        <span>Rappels des nœuds favoris
          <small>Gère les favoris dans Monde → Arbitrages.</small>
        </span>
        <input type="checkbox" checked={reminders.favoriteEnabled} disabled={busy || !reminders.systemEnabled}
          onchange={(event) => changeFavorites(event.currentTarget)}>
      </label>
      <label data-setting="arbitration-lead">
        <span>Minutes avant le début de l’arbitrage</span>
        <input type="number" min="1" max="120" step="1" required
          disabled={busy || !reminders.systemEnabled} value={reminders.leadMinutes}
          onchange={(event) => changeLead(event.currentTarget)}>
      </label>
    {:else if busy}
      <p role="status">Chargement des rappels…</p>
    {/if}
    {#if issue}
      <p class="notice" role="alert">{issue}</p>
      {#if !reminders}
        <button type="button" disabled={busy} onclick={() => configure()}>Recharger les rappels</button>
      {/if}
    {/if}
  </article>
  <article class="rotations" aria-labelledby="world-notifications">
    <h3 id="world-notifications">État du monde
      <button class="info" type="button" aria-label="À propos des alertes du monde"
        aria-expanded={showHelp} aria-controls="world-notifications-help" onclick={() => showHelp = !showHelp}>i</button>
    </h3>
    <p id="world-notifications-help" hidden={!showHelp}>Ces réglages sont partagés avec Monde. Les alertes apparaissent dans la fenêtre principale et dans les notifications système.</p>
    <WorldAlerts standalone inline controls scope="settings" />
  </article>
  <article class="fissures">
    <!-- The main window already monitors these rules. Only mount the editor here. -->
    <WorldAlerts standalone inline controls scope="fissures" />
  </article>
</div>

<style>
  .settings-masonry { columns: 3 320px; column-gap: .85rem; }
  article {
    break-inside: avoid;
    margin-block-end: .85rem;
    padding: 17px;
    border-radius: 13px;
    border: 1px solid var(--border);
    background: var(--panel);
  }
  h3, .fissures :global(.alerts-heading h3) { margin: 0 0 .625rem; font: 600 max(16px, 1rem)/1.45 var(--electron-display); letter-spacing: .03em; }
  label, .rotations :global(label) { display: flex; justify-content: space-between; align-items: center; gap: .7rem; font-size: max(14px, .875rem); color: var(--muted); padding: .34rem .45rem; margin-inline: -.45rem; cursor: pointer; border-radius: .4rem; min-height: 2.2rem; }
  label:hover, .rotations :global(label:hover) { color: inherit; background: color-mix(in srgb, currentColor 5%, transparent); }
  small { display: block; color: var(--muted); font-size: var(--type-small); margin-top: .15rem; }
  input[type="checkbox"], .rotations :global(input[type="checkbox"]) { accent-color: var(--accent); inline-size: 1.1rem; block-size: 1.1rem; margin: 0; cursor: pointer; flex: none; }
  input[type="number"] { inline-size: 5rem; }
  .info { border-radius: 50%; width: 1.15rem; height: 1.15rem; line-height: 1; background: transparent; padding: 0; color: var(--muted); font-size: var(--type-small); }
  .info:hover, .info[aria-expanded=true] { border-color: var(--accent); color: var(--accent); }
  #world-notifications-help { border-inline-start: 2px solid var(--accent); padding-inline-start: .55rem; margin: .55rem 0; color: var(--muted); }
  .rotations :global(.world-alerts.inline) { margin: 0; }
  .rotations :global(.world-alerts.inline fieldset) { display: block; padding-block-start: .25rem; margin: .7rem 0; border-top: 1px solid var(--border); }
  .rotations :global(legend) { padding-inline-end: .45rem; font-weight: 600; }
  .rotations :global(fieldset label) { flex-direction: row-reverse; }
  .rotations :global(.cycle-lead) { display: grid; grid-template-columns: minmax(0, 1fr) 4rem auto; }
  .rotations :global(.cycle-lead input) { inline-size: 4rem; }
  .rotations :global(.lead-time select) { margin-inline-start: auto; max-width: 100%; }
  .fissures :global(.world-alerts.inline) { margin: 0; display: flex; flex-direction: column; }
  .fissures :global(.alerts-window), .fissures :global(legend) { display: none; }
  .fissures :global(form) { order: 1; }
  .fissures :global(.world-alerts:not(:has(.appearance-rules)) .alerts-description)::after {
    display: block;
    content: 'Aucune règle configurée.';
    margin-block: .55rem .25rem;
    font-style: italic;
  }
  .fissures :global(.appearance-rules) { padding: 0; margin: .25rem 0; list-style: none; }
  .fissures :global(.appearance-rules li) { display: flex; align-items: center; justify-content: space-between; gap: .5rem; margin-block-end: .3rem; padding: .4rem; border-radius: .4rem; background: color-mix(in srgb, currentColor 5%, transparent); }
  .fissures :global(.appearance-rules button) { color: var(--danger); flex-shrink: 0; }
  .fissures :global(.world-alerts.inline fieldset) { margin: 0; }
  .fissures :global(.world-alerts.inline select) { max-inline-size: 100%; }
  .fissures :global(.rule-field) { min-width: 0; max-width: 100%; }
</style>
