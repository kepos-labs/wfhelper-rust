<script>
  import { onDestroy, tick } from 'svelte';
  import { normCdf, scenarioTable } from '../../config/shared/arbiMath.ts';
  import { vitusKey } from './arbitrationVitus.js';

  let { run, onSave } = $props();
  const id = $props.id();
  const labels = { worstCase: 'Minimum', unlucky: 'Défavorable', belowAvg: 'Sous la moyenne',
    average: 'Moyenne', aboveAvg: 'Au-dessus de la moyenne', highRoll: 'Favorable', godRoll: 'Exceptionnel' };
  const mean = $derived(run.stats?.expectedVitusMean);
  const std = $derived(run.stats?.expectedVitusStd);
  const model = $derived(mean != null && std != null);
  const luck = $derived.by(() => {
    if (!model || run.vitus == null || !std) return null;
    const p = normCdf(run.vitus, mean, std);
    const level = p >= .99 ? 'godRoll' : p >= .9 ? 'highRoll' : p >= .75 ? 'aboveAvg'
      : p > .25 ? 'average' : p > .1 ? 'belowAvg' : p > .01 ? 'unlucky' : 'worstCase';
    const pct = new Intl.NumberFormat('fr-FR', { style: 'percent', maximumFractionDigits: 1 });
    const tail = Math.min(p, 1 - p);
    return labels[level] + ' · ' + (tail < .001 ? '< 0,1 %' : pct.format(tail)) + (p > .5 ? ' supérieurs' : ' inférieurs');
  });
  let timer;
  let input;
  let pending;
  let error = $state('');
  function commit() {
    clearTimeout(timer);
    if (pending === undefined) return;
    const text = pending;
    pending = undefined;
    try { onSave(run, text); error = ''; }
    catch (reason) { error = String(reason); }
  }
  function edit(event) {
    clearTimeout(timer);
    pending = undefined;
    if (!event.currentTarget.validity.valid) {
      error = 'Saisis un nombre entier positif ou nul.';
      return;
    }
    error = '';
    pending = event.currentTarget.value;
    timer = setTimeout(commit, 600);
  }
  async function restore() {
    clearTimeout(timer);
    pending = undefined;
    try {
      onSave(run, undefined);
      error = '';
      // The persisted and source values can be equal even with an invalid draft.
      await tick();
      if (input) input.value = run.vitus ?? '';
    }
    catch (reason) { error = String(reason); }
  }
  onDestroy(commit);
</script>

<section class="vitus-panel">
  <h3>Essence de Vitus</h3>
  <p>La saisie reste sur cet appareil. Laisse la case vide si la quantité est inconnue.</p>
  <div class="actual">
    <label for={id}>Vitus obtenu</label>
    <input {id} bind:this={input} type="number" min="0" step="1" value={run.vitus ?? ''} disabled={!vitusKey(run)}
      oninput={edit} onblur={commit} onkeydown={e => { if (e.key === 'Enter') commit(); }} />
    {#if luck}<strong>{luck}</strong>{/if}
    {#if run.localVitus}<button onclick={restore}>Rétablir la source</button>{/if}
  </div>
  {#if error}<p role="alert">{error}</p>{/if}
  {#if model}
    <table aria-label="Estimations de Vitus">
      <thead><tr><th>Probabilité</th><th>Vitus estimé</th><th>Scénario</th></tr></thead>
      <tbody>
        {#each scenarioTable({ mean, std }) as scenario}
          <tr><td>{scenario.prob}</td><td>{scenario.total}</td><td>{labels[scenario.key]}</td></tr>
        {/each}
      </tbody>
    </table>
  {/if}
</section>

<style>
  section { min-width: 0; overflow-x: auto; padding: 1.25rem; background: var(--panel); border: 1px solid var(--border); border-radius: .62rem; }
  table { min-width: 0; width: 100%; font-size: var(--type-small); border-collapse: collapse; }
  th, td { padding: .375rem .5rem; border-bottom: 1px solid var(--border); text-align: left; }
  th { color: var(--muted); font-weight: 500; }
  td:nth-child(2) { font-weight: 700; }
  h3 { margin: 0; font-size: max(12px, .9rem); color: var(--muted); text-transform: uppercase; }
  p { color: var(--muted); font-size: var(--type-small); }
  .actual { display:flex; flex-wrap:wrap; align-items:center; gap:.75rem; background:var(--control); padding:.6rem; margin-bottom:.8rem; border-radius:.4rem; }
  input { width: 6rem; text-align:center; }
  strong { color:var(--accent); }
</style>
