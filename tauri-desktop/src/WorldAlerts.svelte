<script>
  import { untrack } from 'svelte';
  import { alertsEnabled, CYCLES, dueWorldAlerts, MINUTES, readWorldAlerts, TIERS } from './worldAlerts.js';
  import { worldDate } from './worldDisplay.js';

  let { data, now, refresh } = $props();
  const key = 'wfhelper-rust:rotation-alerts-v1';
  const refreshInterval = 5 * 60_000;
  let state = $state.raw(load());
  let pending = $state.raw([]);
  let warning = $state('');
  let announcement = $state('');
  let settingsControl = $state(null);

  function load() {
    try {
      const raw = localStorage.getItem(key);
      if (raw && raw.length <= 512 * 1024) return readWorldAlerts(JSON.parse(raw), Date.now());
    } catch {}
    return readWorldAlerts(null, Date.now());
  }

  function save(next) {
    state = next;
    try {
      localStorage.setItem(key, JSON.stringify(next));
      warning = '';
    } catch {
      warning = 'Préférences et rappels conservés pour cette session.';
    }
  }

  function setPreferences(value) {
    save({ ...state, settings: { ...state.settings, ...value } });
  }

  function toggle(field, value, checked) {
    const choices = state.settings[field];
    setPreferences({ [field]: checked ? [...choices, value] : choices.filter(choice => choice !== value) });
  }

  function evaluate(world, current, time) {
    const due = dueWorldAlerts(world, current.settings, current.seen, time);
    if (!due.length) return;
    const seen = Object.fromEntries(Object.entries(current.seen).filter(([, end]) => end > time));
    for (const entry of due) seen[entry.id] = entry.end;
    save({ ...current, seen });
    pending = [...pending, ...due].slice(-30);
    announcement = due.length === 1 ? due[0].label + ' à ' + worldDate.format(due[0].end)
      : due.length + ' nouvelles alertes de rotation.';
  }

  $effect(() => {
    const world = data;
    const current = state;
    const time = now;
    if (alertsEnabled(current.settings)) untrack(() => evaluate(world, current, time));
  });

  const monitoring = $derived(alertsEnabled(state.settings));
  $effect(() => {
    if (!monitoring) return;
    if (!untrack(() => data?.source && Date.now() - data.source < refreshInterval)) {
      untrack(() => refresh());
    }
    const interval = setInterval(refresh, refreshInterval);
    return () => clearInterval(interval);
  });

  function dismiss() {
    pending = [];
    announcement = 'Alertes effacées.';
    settingsControl?.focus();
  }
</script>

<section class="world-alerts" aria-label="Alertes de rotation">
  <details>
    <summary bind:this={settingsControl}>Alertes de rotation</summary>
    <p>Les rappels s’affichent ici pendant que Monde est ouvert.</p>
    <label for="rotation-minutes">Anticipation</label>
    <select id="rotation-minutes" value={state.settings.minutes}
      onchange={(event) => setPreferences({ minutes: Number(event.currentTarget.value) })}>
      {#each MINUTES as minutes}<option value={minutes}>{minutes} min avant la fin</option>{/each}
    </select>
    <fieldset>
      <legend>Vendeur</legend>
      <label><input type="checkbox" checked={state.settings.baro}
        onchange={(event) => setPreferences({ baro: event.currentTarget.checked })}> Départ de Baro</label>
    </fieldset>
    <fieldset>
      <legend>Fin de cycle</legend>
      {#each CYCLES as cycle}<label><input type="checkbox" checked={state.settings.cycles.includes(cycle)}
        onchange={(event) => toggle('cycles', cycle, event.currentTarget.checked)}> {cycle}</label>{/each}
    </fieldset>
    <fieldset>
      <legend>Fin de fissure</legend>
      {#each TIERS as tier}<label><input type="checkbox" checked={state.settings.tiers.includes(tier)}
        onchange={(event) => toggle('tiers', tier, event.currentTarget.checked)}> {tier}</label>{/each}
    </fieldset>
    {#if warning}<p role="status">{warning}</p>{/if}
  </details>
  <span class="sr-only" role="status">{announcement}</span>
  {#if pending.length}
    <div class="rotation-messages">
      <ul>
        {#each pending as entry (entry.id)}
          <li>{entry.label} · <time datetime={new Date(entry.end).toISOString()}>{worldDate.format(entry.end)}</time></li>
        {/each}
      </ul>
      <button type="button" onclick={dismiss}>Effacer les alertes affichées</button>
    </div>
  {/if}
</section>

<style>
  .world-alerts { margin-block: 1rem; }
  .world-alerts summary { cursor: pointer; color: var(--accent); }
  .world-alerts fieldset { display: flex; flex-wrap: wrap; gap: .35rem .8rem; margin-block: .55rem; border: 1px solid var(--border); }
  .world-alerts input { accent-color: var(--accent); }
  .rotation-messages { margin-block-start: .55rem; background: var(--panel); border: 1px solid var(--border); border-radius: .55rem; padding: .55rem .8rem; }
  .rotation-messages ul { margin-block: .3rem .55rem; padding-inline-start: 1.15rem; }
</style>
