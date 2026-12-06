<script>
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { worldDate, remaining } from './worldDisplay.js';

  let { now } = $props();
  const HOUR = 3600000;
  const PAGE_SIZE = 70;
  const DAYS = [7, 14, 30, 60];
  const PRESETS = 'wfhelper-rust:arbitration-filters';
  const number = new Intl.NumberFormat('fr-FR');
  const day = new Intl.DateTimeFormat('fr-FR', { weekday: 'long', month: 'short', day: 'numeric' });
  const time = new Intl.DateTimeFormat('fr-FR', { hour: '2-digit', minute: '2-digit' });
  const collator = new Intl.Collator('fr-FR');
  let data = $state.raw(null);
  let warning = $state('');
  let busy = $state(false);
  let days = $state(7);
  let query = $state('');
  let mission = $state('');
  let faction = $state('');
  let node = $state('');
  let page = $state(0);
  let presets = $state([]);
  let presetName = $state('');
  let selected = $state('');
  let table = $state(null);
  const catalog = $derived(data?.rows ?? []);
  const options = (key) => [...new Set(catalog.map(row => row[key]).filter(Boolean))].sort(collator.compare);
  const missions = $derived(options('mission'));
  const factions = $derived(options('faction'));
  const nodes = $derived([...new Map(catalog.map(row => [row.nodeId, row.node]))].sort((a, b) => collator.compare(a[1], b[1])));
  const rows = $derived.by(() => {
    const terms = query.toLowerCase().trim().split(/[\s,]+/).filter(Boolean);
    return catalog.filter(row => row.epochMs + HOUR > now && row.epochMs <= now + days * 24 * HOUR
      && (!node || row.nodeId === node) && (!mission || row.mission === mission)
      && (!faction || row.faction === faction)
      && terms.every(term => [row.node, row.nodeId, row.mission, row.faction].some(value => value?.toLowerCase().includes(term))));
  });
  const pages = $derived(Math.ceil(rows.length / PAGE_SIZE));
  const currentPage = $derived(Math.min(page, Math.max(0, pages - 1)));
  const paged = $derived(rows.slice(currentPage * PAGE_SIZE, (currentPage + 1) * PAGE_SIZE));

  async function refresh() {
    if (busy) return;
    busy = true;
    warning = '';
    try {
      data = await invoke('arbitration_schedule');
      warning = data.warning ?? '';
      goTo(0);
    } catch (reason) { warning = String(reason); }
    finally { busy = false; }
  }

  function goTo(next) {
    page = next;
    if (table) table.scrollTop = 0;
  }

  function save() {
    const name = presetName.trim();
    if (!name) return;
    presets = [...presets.filter(item => item.name.toLowerCase() !== name.toLowerCase()),
      { name, query, mission, faction, node, days }].sort((a, b) => collator.compare(a.name, b.name));
    try { localStorage.setItem(PRESETS, JSON.stringify(presets)); } catch {}
    selected = name;
    presetName = '';
  }

  function apply() {
    const preset = presets.find(item => item.name === selected);
    if (!preset) return;
    ({ query, mission, faction, node, days } = preset);
    goTo(0);
  }

  onMount(() => {
    try {
      const saved = JSON.parse(localStorage.getItem(PRESETS) ?? '[]');
      if (Array.isArray(saved)) presets = saved.filter(item => item && DAYS.includes(item.days)
        && ['name', 'query', 'mission', 'faction', 'node'].every(key => typeof item[key] === 'string'));
    } catch {}
    refresh();
  });
</script>

<section aria-labelledby="arbitration-title">
  <header>
    <div><h2 id="arbitration-title">Arbitrages</h2><p>{data ? 'browse.wf · ' + worldDate.format(data.source) : 'Calendrier browse.wf'}</p></div>
    <button type="button" disabled={busy} onclick={refresh}>Actualiser le calendrier</button>
  </header>
  {#if warning}<p class="notice" role="status">{warning}</p>{/if}
  {#if busy && !data}<p role="status">Chargement du calendrier…</p>{/if}
  {#if data}
    <search class="arbitration-filters" aria-label="Filtrer les arbitrages">
      <label for="arbi-query">Recherche<input id="arbi-query" type="search" bind:value={query} oninput={() => goTo(0)}></label>
      <label for="arbi-days">Période<select id="arbi-days" bind:value={days} onchange={() => goTo(0)}>
        {#each DAYS as length}<option value={length}>{length} jours</option>{/each}
      </select></label>
      <label for="arbi-node">Nœud<select id="arbi-node" bind:value={node} onchange={() => goTo(0)}>
        <option value="">Tous</option>
        {#each nodes as [id, label] (id)}<option value={id}>{label}</option>{/each}
      </select></label>
      <label for="arbi-mission">Mission<select id="arbi-mission" bind:value={mission} onchange={() => goTo(0)}>
        <option value="">Toutes</option>
        {#each missions as value}<option value={value}>{value}</option>{/each}
      </select></label>
      <label for="arbi-faction">Faction<select id="arbi-faction" bind:value={faction} onchange={() => goTo(0)}>
        <option value="">Toutes</option>
        {#each factions as value}<option value={value}>{value}</option>{/each}
      </select></label>
    </search>
    <details>
      <summary>Préréglages</summary>
      <div class="arbitration-presets">
        <label for="arbi-save">Nom du préréglage<input id="arbi-save" maxlength="60" bind:value={presetName}></label>
        <button type="button" onclick={save} disabled={!presetName.trim()}>Enregistrer les filtres</button>
        {#if presets.length}
          <label for="arbi-presets">Préréglage<select id="arbi-presets" bind:value={selected}>
            <option value="">Sélectionner</option>
            {#each presets as preset (preset.name)}<option value={preset.name}>{preset.name}</option>{/each}
          </select></label>
          <button type="button" onclick={apply} disabled={!selected}>Appliquer</button>
        {/if}
      </div>
    </details>
    <p id="arbitration-results" role="status">{number.format(rows.length)} créneau{rows.length === 1 ? '' : 'x'}</p>
    {#if paged.length}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable results need a keyboard focus target.) -->
      <div class="inventory-table arbitration-table" bind:this={table} tabindex="0" role="region" aria-labelledby="arbitration-results">
        <table>
          <thead><tr><th scope="col">Nœud</th><th scope="col">Mission</th><th scope="col">Faction</th><th scope="col">Heure locale</th><th scope="col">Créneau</th></tr></thead>
          <tbody>
            {#each paged as row (row.epochMs + ':' + row.nodeId)}
              <tr><th scope="row">{row.node}</th><td>{row.mission ?? '—'}</td><td>{row.faction ?? '—'}</td>
                <td>{day.format(row.epochMs)} · {time.format(row.epochMs)}</td>
                <td>{row.epochMs <= now ? 'En cours · ' + remaining(row.epochMs + HOUR, now) : 'Dans ' + remaining(row.epochMs, now)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      {#if pages > 1}
        <div class="inventory-pages" aria-label="Pages du calendrier">
          <button disabled={currentPage === 0} onclick={() => goTo(currentPage - 1)}>Précédente</button>
          <span>{currentPage + 1} / {pages}</span>
          <button disabled={currentPage + 1 === pages} onclick={() => goTo(currentPage + 1)}>Suivante</button>
        </div>
      {/if}
    {:else}<p>Aucun créneau ne correspond à ces filtres.</p>{/if}
  {/if}
</section>

<style>
  .arbitration-filters, .arbitration-presets {
    display: flex; flex-wrap: wrap; align-items: end; gap: .55rem;
    margin-block: .8rem;
  }
  label { display: grid; gap: .25rem; min-inline-size: 0; color: var(--muted); }
  select, input { max-inline-size: 100%; }
  summary { cursor: pointer; }
  .arbitration-table { max-block-size: 55vh; }
  .arbitration-table table { min-inline-size: 34rem; }
  tbody th { position: sticky; inset-inline-start: 0; background: var(--panel); }
</style>
