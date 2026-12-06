<script>
  import { untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { alertsEnabled, CYCLES, DIFFICULTIES, dueWorldAlerts, fissureRuleKey, MAX_RULES, MINUTES, MISSIONS,
    newFissureAlerts, PLANETS, readWorldAlerts, TIERS } from './worldAlerts.js';
  import { worldDate } from './worldDisplay.js';
  import { WORLD_ALERT_REFRESH_MS } from './worldRefresh.js';

  let { data, refresh, controls, showMessages, navigateToSettings, standalone = false } = $props();
  const key = 'wfhelper-rust:rotation-alerts-v1';
  let state = $state.raw(load());
  let pending = $state.raw([]);
  let warning = $state('');
  let announcement = $state('');
  let notificationWarning = $state('');
  let settingsControl = $state(null);
  let settingsExpanded = $state(untrack(() => standalone));
  let messagesControl = $state(null);
  let windowError = $state('');
  let openingWindow = $state(false);
  let rule = $state({ tier: 'any', mission: 'any', mode: 'any', planet: 'any' });
  let previous = null;
  let now = $state(Date.now());
  const fields = [
    { key: 'tier', label: 'Ère', any: 'Toutes les ères', choices: TIERS },
    { key: 'mission', label: 'Type de mission', any: 'Toutes les missions', choices: MISSIONS },
    { key: 'mode', label: 'Difficulté', any: DIFFICULTIES.any, choices: ['normal', 'steel'] },
    { key: 'planet', label: 'Planète', any: 'Toutes les planètes', choices: PLANETS },
  ];

  function load(fallback = null) {
    try {
      const raw = localStorage.getItem(key);
      if (raw && raw.length <= 512 * 1024) return readWorldAlerts(JSON.parse(raw), Date.now());
    } catch {}
    return fallback ?? readWorldAlerts(null, Date.now());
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
    const latest = load(state);
    save({ ...latest, settings: {
      ...latest.settings, ...(typeof value === 'function' ? value(latest.settings) : value),
    } });
  }

  function toggle(field, value, checked) {
    setPreferences(settings => ({
      [field]: checked ? [...new Set([...settings[field], value])] : settings[field].filter(choice => choice !== value),
    }));
  }

  function syncPreferences(event) {
    if (event.storageArea === localStorage && (event.key === key || event.key === null)) state = load();
  }

  async function openWindow() {
    if (openingWindow) return;
    openingWindow = true;
    windowError = '';
    try { await invoke('open_world_window', { panel: 'fissure-alerts' }); }
    catch (error) { windowError = String(error); }
    finally { openingWindow = false; }
  }

  function evaluate(world, current, time) {
    if (world?.partial) return;
    const due = [...dueWorldAlerts(world, current.settings, current.seen, time),
      ...newFissureAlerts(previous, world, current.settings, current.seen, time)];
    if (Number.isSafeInteger(world?.source) && (previous?.source ?? 0) < world.source) previous = world;
    if (!due.length) return;
    const seen = Object.fromEntries(Object.entries(current.seen).filter(([, end]) => end > time));
    for (const entry of due) seen[entry.id] = entry.end;
    save({ ...load(current), seen });
    pending = [...pending, ...due].slice(-30);
    announcement = due.length === 1 ? due[0].label + ' à ' + worldDate.format(due[0].end)
      : due.length + ' nouvelles alertes de rotation.';
  }

  $effect(() => {
    if (standalone) return;
    const world = data;
    const current = state;
    const time = now;
    untrack(() => evaluate(world, current, time));
  });

  const notificationSettings = $derived.by(() => {
    const { minutes, baro, baroArrival, varziaRotation, cycles, tiers, rules } = state.settings;
    return JSON.stringify({ minutes, baro, baroArrival, varziaRotation, cycles, tiers, rules });
  });
  let configuration = Promise.resolve();
  $effect(() => {
    if (standalone) return;
    const settings = JSON.parse(notificationSettings);
    // Keep rapid preference changes in order even if earlier invocations take longer.
    configuration = configuration.then(() => invoke('configure_world_alerts', { settings }))
      .catch(() => { notificationWarning = 'Rappels système indisponibles. Les alertes restent visibles ici.'; });
  });

  const monitoring = $derived(alertsEnabled(state.settings));
  $effect(() => {
    if (standalone || !monitoring) return;
    now = Date.now();
    untrack(() => refresh());
    const interval = setInterval(refresh, WORLD_ALERT_REFRESH_MS);
    const timer = setInterval(() => { now = Date.now(); }, 1000);
    return () => { clearInterval(interval); clearInterval(timer); };
  });

  function dismiss() {
    pending = [];
    notificationWarning = '';
    announcement = 'Alertes effacées.';
    (settingsControl ?? messagesControl)?.focus();
  }

  function addRule(event) {
    event.preventDefault();
    setPreferences(({ rules }) => ({
      rules: rules.length >= MAX_RULES || rules.some(row => fissureRuleKey(row) === fissureRuleKey(rule))
        ? rules : [...rules, { ...rule }],
    }));
  }

  function removeRule(id) {
    setPreferences(({ rules }) => ({ rules: rules.filter(row => fissureRuleKey(row) !== id) }));
  }

  function fieldLabel(field, value) {
    return value === 'any' ? field.any : field.key === 'mode' ? DIFFICULTIES[value] : value;
  }
</script>

<svelte:window onstorage={syncPreferences} />
{#if controls || (showMessages && pending.length)}
<section class="world-alerts" aria-label="Alertes de rotation" bind:this={messagesControl} tabindex="-1">
  {#if controls}
  <details bind:open={settingsExpanded}>
    <summary bind:this={settingsControl}>Alertes de rotation</summary>
    {#if !standalone}
      <button type="button" disabled={openingWindow} onclick={openWindow}>Ouvrir les alertes en fenêtre</button>
      {#if windowError}<p class="notice" role="status">{windowError}</p>{/if}
    {/if}
    <p>{standalone ? 'Les rappels apparaissent dans la fenêtre principale et dans les notifications système.'
      : 'Les rappels restent visibles dans les autres onglets et déclenchent aussi une notification système.'}</p>
    <label for="rotation-minutes">Anticipation</label>
    <select id="rotation-minutes" value={state.settings.minutes}
      onchange={(event) => setPreferences({ minutes: Number(event.currentTarget.value) })}>
      {#each MINUTES as minutes}<option value={minutes}>{minutes} min avant la fin</option>{/each}
    </select>
    <fieldset>
      <legend>Vendeurs</legend>
      <label><input type="checkbox" checked={state.settings.baro}
        onchange={(event) => setPreferences({ baro: event.currentTarget.checked })}> Départ de Baro</label>
      <label><input type="checkbox" checked={state.settings.baroArrival}
        onchange={(event) => setPreferences({ baroArrival: event.currentTarget.checked })}> Arrivée de Baro</label>
      <label><input type="checkbox" checked={state.settings.varziaRotation}
        onchange={(event) => setPreferences({ varziaRotation: event.currentTarget.checked })}> Nouvelle rotation de Varzia</label>
    </fieldset>
    <fieldset>
      <legend>Cycles · rappel avant la fin et nouvelle phase</legend>
      {#each CYCLES as cycle}<label><input type="checkbox" checked={state.settings.cycles.includes(cycle)}
        onchange={(event) => toggle('cycles', cycle, event.currentTarget.checked)}> {cycle}</label>{/each}
    </fieldset>
    <fieldset>
      <legend>Fin de fissure</legend>
      {#each TIERS as tier}<label><input type="checkbox" checked={state.settings.tiers.includes(tier)}
        onchange={(event) => toggle('tiers', tier, event.currentTarget.checked)}> {tier}</label>{/each}
    </fieldset>
    <form onsubmit={addRule}>
      <fieldset>
        <legend>Apparition de fissures</legend>
        {#each fields as field (field.key)}
          <div class="rule-field">
            <label for={'appearance-' + field.key}>{field.label}</label>
            <select id={'appearance-' + field.key} bind:value={rule[field.key]}>
              <option value="any">{field.any}</option>
              {#each field.choices as value}<option {value}>{fieldLabel(field, value)}</option>{/each}
            </select>
          </div>
        {/each}
        <button type="submit" disabled={state.settings.rules.length >= MAX_RULES ||
          state.settings.rules.some(row => fissureRuleKey(row) === fissureRuleKey(rule))}>Ajouter la règle</button>
      </fieldset>
    </form>
    {#if state.settings.rules.length}
      <ul class="appearance-rules">
        {#each state.settings.rules as entry (fissureRuleKey(entry))}
          {@const label = fields.map(field => fieldLabel(field, entry[field.key])).join(' · ')}
          <li>{label} <button type="button" aria-label={'Retirer la règle ' + label}
            onclick={() => removeRule(fissureRuleKey(entry))}>Retirer</button></li>
        {/each}
      </ul>
    {/if}
    {#if warning}<p role="status">{warning}</p>{/if}
  </details>
  {/if}
  <span class="sr-only" role="status">{announcement}</span>
  {#if showMessages && pending.length}
    <div class="rotation-messages">
      <ul>
        {#each pending as entry (entry.id)}
          <li>{entry.label} · {entry.kind === 'appearance' ? 'Fin à ' : ''}<time datetime={new Date(entry.end).toISOString()}>{worldDate.format(entry.end)}</time></li>
        {/each}
      </ul>
      <button type="button" onclick={dismiss}>Effacer les alertes affichées</button>
      {#if !controls}<button type="button" onclick={navigateToSettings}>Voir les fissures</button>{/if}
      {#if notificationWarning}<p role="status">{notificationWarning}</p>{/if}
    </div>
  {/if}
</section>
{/if}

<style>
  .world-alerts { margin-block: 1rem; }
  .world-alerts summary { cursor: pointer; color: var(--accent); }
  .world-alerts fieldset { display: flex; flex-wrap: wrap; gap: .35rem .8rem; margin-block: .55rem; border: 1px solid var(--border); }
  .world-alerts input { accent-color: var(--accent); }
  .rule-field { display: grid; align-content: end; gap: .25rem; }
  .rotation-messages { margin-block-start: .55rem; background: var(--panel); border: 1px solid var(--border); border-radius: .55rem; padding: .55rem .8rem; }
  .rotation-messages ul { margin-block: .3rem .55rem; padding-inline-start: 1.15rem; }
</style>
