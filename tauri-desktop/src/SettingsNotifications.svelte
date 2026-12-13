<script>
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import WorldAlerts from './WorldAlerts.svelte';

  let reminders = $state.raw(null);
  let busy = $state(false);
  let issue = $state('');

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

  onMount(() => { void configure(); });
</script>

<div class="settings-masonry">
  <article aria-labelledby="desktop-notifications">
    <h3 id="desktop-notifications">Notifications système</h3>
    {#if reminders}
      <label>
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
      <label>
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
      <button type="button" disabled={busy} onclick={() => configure()}>Recharger les rappels</button>
    {/if}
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
    padding: 1rem;
    border-radius: .75rem;
    border: 1px solid var(--border);
    background: var(--panel);
  }
  h3 { margin: 0 0 .625rem; font: 600 max(12px, .95rem)/1.45 var(--electron-display); letter-spacing: .03em; }
  label { display: flex; justify-content: space-between; align-items: center; gap: .75rem; font-size: max(12px, .875rem); padding-block: .35rem; }
  small { display: block; color: var(--muted); font-size: var(--type-small); }
  input[type="checkbox"] { accent-color: var(--accent); }
  input[type="number"] { inline-size: 5rem; }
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
  .fissures :global(.appearance-rules li) { display: flex; align-items: center; justify-content: space-between; gap: .5rem; margin-block-end: .3rem; }
  .fissures :global(.world-alerts.inline fieldset) { margin: 0; }
  .fissures :global(.world-alerts.inline select) { max-inline-size: 100%; }
</style>
