<script>
  import { onMount, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Arbitrations from './Arbitrations.svelte';
  import Baro from './Baro.svelte';
  import WorldTracker from './WorldTracker.svelte';
  import NightwaveShop from './NightwaveShop.svelte';
  import WorldAlerts from './WorldAlerts.svelte';
  import WorldBounties from './WorldBounties.svelte';
  import WorldVendors from './WorldVendors.svelte';
  import WorldCircuit from './WorldCircuit.svelte';
  import { worldDate as date, remaining } from './worldDisplay.js';

  let { data, busy, error, refresh, tab = $bindable('Cycles') } = $props();
  const count = new Intl.NumberFormat('fr-FR');
  const modes = ['Normale', 'Route de l’Acier', 'Tempête du Néant', 'Tempête · Route de l’Acier'];
  let now = $state(Date.now());
  let mode = $state('');
  let era = $state('');

  const intervals = $derived((data?.fissures ?? []).filter((row) =>
    row.end > now && (!mode || mode === row.mode) && (!era || era === row.tier)));
  const eras = $derived([...new Set((data?.fissures ?? []).map((row) => row.tier))]);
  const activities = $derived(data?.activities);
  const trackerVisible = $derived(tab === 'Cycles' || tab === 'Quotidien / Hebdo');
  let evidence = $state.raw(null);
  let evidenceWarning = $state('');
  let nightwaveProgress = $state.raw(null);
  let nightwaveWarning = $state('');
  let rotations = $state.raw(null);
  $effect(() => {
    if (tab !== 'Vendeurs' && tab !== 'Quotidien / Hebdo') return;
    let active = true;
    let pending = false;
    async function refreshRotations() {
      if (pending) return;
      pending = true;
      try {
        const result = await invoke('adversary_vendor_snapshot');
        if (active) rotations = result;
      } catch {
        if (active) rotations = null;
      } finally {
        pending = false;
      }
    }
    refreshRotations();
    const timer = setInterval(refreshRotations, 30_000);
    return () => { active = false; clearInterval(timer); };
  });
  $effect(() => {
    const season = activities?.nightwaveSeason;
    const acts = (activities?.nightwave ?? []).filter(act => typeof act.id === 'string'
      && Number.isSafeInteger(act.start) && Number.isSafeInteger(act.end));
    const visible = tab === 'Quotidien / Hebdo' ? season : null;
    nightwaveProgress = null;
    nightwaveWarning = '';
    if (!visible?.number) return;
    let active = true;
    let pending = false;
    async function refreshNightwaveProgress() {
      if (pending) return;
      pending = true;
      try {
        const result = await invoke('nightwave_tracker', { visible: { ...visible, acts } });
        if (active) {
          nightwaveProgress = result;
          nightwaveWarning = '';
        }
      } catch {
        if (active) nightwaveWarning = 'Progression des Ondes nocturnes momentanément indisponible.';
      } finally {
        pending = false;
      }
    }
    refreshNightwaveProgress();
    const timer = setInterval(refreshNightwaveProgress, 30_000);
    return () => { active = false; clearInterval(timer); };
  });
  $effect(() => {
    const resets = activities?.resets ?? [];
    if (!trackerVisible) return;
    let active = true;
    let pending = false;
    evidence = null;
    evidenceWarning = '';
    async function refreshEvidence() {
      if (pending) return;
      pending = true;
      try {
        const result = await invoke('world_tracker_evidence', { resets });
        if (active) {
          evidence = result.rows;
          evidenceWarning = result.warning ?? '';
        }
      } catch {
        if (active) {
          evidence = null;
          evidenceWarning = 'Progression automatique momentanément indisponible.';
        }
      } finally {
        pending = false;
      }
    }
    refreshEvidence();
    const timer = setInterval(refreshEvidence, 30_000);
    return () => { active = false; clearInterval(timer); };
  });
  let trackerTab = $state(null);
  async function openTracker() {
    tab = 'Quotidien / Hebdo';
    await tick();
    trackerTab?.focus();
  }
  onMount(() => {
    const timer = setInterval(() => { now = Date.now(); }, 1000);
    return () => clearInterval(timer);
  });
</script>

<header>
  <div><h1>Monde</h1><p>{data?.source ? 'WFCD · PC · ' + date.format(data.source) : 'État du monde · PC'}</p></div>
  <button onclick={refresh} disabled={busy}>Actualiser</button>
</header>
<WorldAlerts {data} {now} {refresh} />
<div class="eras" aria-label="Vues du monde">
  {#each ['Cycles', 'Circuit', 'Fissures', 'Baro', 'Vendeurs', 'Activités', 'Mises à prix', 'Réinitialisations', 'Quotidien / Hebdo', 'Ondes nocturnes', 'Arbitrages'] as label}
    {#if label === 'Quotidien / Hebdo'}
      <button bind:this={trackerTab} aria-pressed={tab === label} onclick={() => { tab = label; }}>{label}</button>
    {:else}
      <button aria-pressed={tab === label} onclick={() => { tab = label; }}>{label}</button>
    {/if}
  {/each}
</div>
{#if tab === 'Arbitrages'}
  <Arbitrations {now} />
{:else}
{#if error}<p class="notice" role="status">{data ? 'Dernier relevé conservé · ' : ''}{error}</p>{/if}
{#if busy && !data}<p role="status">Chargement du monde…</p>{/if}
{#if tab === 'Cycles'}
  <WorldTracker {activities} circuitSteel={data?.circuit} {now} {evidence} {evidenceWarning} {openTracker} />
{/if}
{#if tab === 'Baro'}
  <Baro visit={data?.baro} {now} />
{:else if tab === 'Quotidien / Hebdo'}
  <WorldTracker {activities} circuitSteel={data?.circuit} {now} {evidence} {evidenceWarning} {nightwaveProgress} {nightwaveWarning} {rotations} />
{:else if tab === 'Ondes nocturnes'}
  <NightwaveShop />
{:else if tab === 'Vendeurs'}
  <WorldVendors vendors={activities?.vendors} {rotations} {now} />
{:else if tab === 'Circuit'}
  <WorldCircuit calendar={activities?.circuitCalendar} source={data?.source} {now} />
{:else if data}
  {#if tab === 'Cycles'}
    <div class="cards">
      {#each data.cycles as cycle (cycle.name)}
        <article><h2>{cycle.name}</h2><p>{cycle.end > now ? cycle.phase + ' · ' : ''}{remaining(cycle.end, now)}</p></article>
      {/each}
      {#if activities?.circuitNormal?.length}
        <article><h2>Circuit · Normal</h2><p>{activities.circuitNormal.join(' · ')}</p></article>
      {/if}
      {#if data.circuit.length}
        <article><h2>Circuit · Route de l’Acier</h2><p>{data.circuit.join(' · ')}</p></article>
      {/if}
    </div>
  {:else if tab === 'Fissures'}
    <div class="filters">
      <label>Mode<select bind:value={mode}><option value="">Tous</option>{#each modes as label}<option value={label}>{label}</option>{/each}</select></label>
      <label>Ère<select bind:value={era}><option value="">Toutes</option>{#each eras as label}<option value={label}>{label}</option>{/each}</select></label>
    </div>
    <p>{intervals.length} fissure{intervals.length === 1 ? '' : 's'}</p>
    <div class="cards">
      {#each intervals as fissure}
        <article><h2>{fissure.node}</h2><p>{fissure.tier} · {fissure.mission} · {fissure.mode}</p><p>{remaining(fissure.end, now)}</p></article>
      {/each}
    </div>
  {:else if tab === 'Activités'}
    {#if activities}
      {#if activities.events.length || activities.alerts.length || activities.invasions.length || activities.nightwave.length}
        {#each [['Événements et alertes', [...activities.events, ...activities.alerts]], ['Invasions', activities.invasions], ['Ondes nocturnes', activities.nightwave]] as [heading, rows]}
          {#if rows.length}
            <section class="world-section" aria-label={heading}>
              <h2>{heading}</h2>
              <div class="cards">
                {#each rows as row}
                  {#if row.end == null || row.end > now}
                    <article>
                      <h3>{row.name}</h3>
                      {#if row.location}<p>{row.location}</p>{/if}
                      {#if row.detail}<p>{row.detail}</p>{/if}
                      {#if row.end != null}<p>{remaining(row.end, now)}</p>{/if}
                      {#if row.points != null}<p>{count.format(row.points)} points · {row.elite ? 'Élite' : row.daily ? 'Quotidien' : 'Hebdomadaire'}</p>{/if}
                      {#if row.rewards?.length}<p>{row.rewards.join(' · ')}</p>{/if}
                      {#if row.progress != null}<progress max="100" value={row.progress} aria-label={'Avancée de ' + row.name}></progress>{/if}
                      {#if row.attackRewards?.length}<p>{row.attacker ?? 'Attaquants'} · {row.attackRewards.join(' · ')}</p>{/if}
                      {#if row.defendRewards?.length}<p>{row.defender ?? 'Défenseurs'} · {row.defendRewards.join(' · ')}</p>{/if}
                    </article>
                  {/if}
                {/each}
              </div>
            </section>
          {/if}
        {/each}
      {:else}<p>Aucune activité renseignée dans le relevé.</p>{/if}
    {/if}
  {:else if tab === 'Mises à prix'}
    <WorldBounties bounties={activities?.bounties} {now} />
  {:else if tab === 'Réinitialisations'}
    <div class="cards">
      {#each activities?.resets ?? [] as reset}
        <article>
          <h2>{reset.name}</h2><p>{remaining(reset.end, now)}</p>
          <ul>{#each reset.missions as mission}
            <li>{mission.node ?? mission.type}{mission.node && mission.type ? ' · ' + mission.type : ''}{mission.modifier ? ' · ' + mission.modifier : ''}</li>
          {/each}</ul>
        </article>
      {/each}
      {#if activities?.steel}
        {@const steel = activities.steel}
        <article><h2>Route de l’Acier</h2><p>{steel.name}{steel.cost != null ? ' · ' + count.format(steel.cost) + ' essences d’acier' : ''}</p>
          {#if steel.end != null}<p>{remaining(steel.end, now)}</p>{/if}
        </article>
      {/if}
    </div>
  {/if}
{/if}
{/if}

<style>
  .world-section { margin-block: 1.5rem; }
  .world-section > h2 { margin-block-end: .65rem; }
  .world-section h3 { margin: 0; font-size: 1.08rem; }
  progress { inline-size: 100%; accent-color: var(--accent); }
  ul { padding-inline-start: 1.2rem; }
</style>
