<script>
  import { enemySpawnGroups } from '../../src/lib/enemies/enemySpawnGroups.ts';
  let { info } = $props();
  let expanded = $state(false);
  const nodes = $derived(info?.spawn_nodes ?? []);
  const planets = $derived(info?.enemy?.planets ?? []);
  const groups = $derived(enemySpawnGroups({
    planets, tileSets: info?.enemy?.tiles ?? [], missions: info?.enemy?.missions ?? [],
  }, planets.length ? [] : [...new Set(nodes.map(row => row.planet))]));
  const labels = { 'enemy.planets': 'Planètes', 'enemy.tileSets': 'Décors', 'enemy.missions': 'Missions' };
</script>

{#each groups as group}
  <div class="spawn-planets" data-wiki-spawn-group>
    <span>{labels[group.labelKey] ?? 'Planètes des décors'}</span>
    <div>{group.values.join(', ')}</div>
  </div>
{/each}
{#if nodes.length}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable table on narrow screens.) -->
  <div data-enemy-nodes role="region" aria-label="Nœuds du Réseau stellaire" tabindex="0">
    <table>
      <thead><tr><th>Planète</th><th>Nœud</th><th>Mission</th><th>Niveau</th><th>Décor</th></tr></thead>
      <tbody>
        {#each (expanded ? nodes : nodes.slice(0, 12)) as row (row.id)}
          <tr data-enemy-node-row={row.id}><td>{row.planet}</td><td>{row.node}</td>
            <td>{row.mission}{row.darkSector ? ' (Secteur obscur)' : ''}</td>
            <td>{row.minLevel}–{row.maxLevel}</td><td>{row.tileSet ?? '—'}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
  {#if nodes.length > 12}
    <button type="button" class="spawn-toggle" data-enemy-nodes-toggle aria-expanded={expanded}
      onclick={() => { expanded = !expanded; }}>{expanded ? 'Réduire la liste' : 'Afficher les ' + nodes.length + ' nœuds'}</button>
  {/if}
{:else if !groups.length && info?.enemy?.factionPlanets?.length}
  <div data-enemy-faction-planets>
    <span>Planètes typiques · {info.enemy.faction}</span>
    <div>
      {#each info.enemy.factionPlanets as planet (planet)}
        <span>{planet}</span>
      {/each}
    </div>
  </div>
{/if}

<style>
  [data-enemy-faction-planets] { display: grid; gap: .375rem; margin-block-start: .375rem; color: var(--muted); }
  [data-enemy-faction-planets] > span { font-size: var(--type-small); line-height: 1rem; text-transform: uppercase; letter-spacing: .05em; }
  [data-enemy-faction-planets] div { display: flex; flex-wrap: wrap; gap: .375rem; }
  [data-enemy-faction-planets] div span { font-size: var(--type-small); line-height: 1.5; border: 1px solid var(--border); border-radius: .375rem; padding: .125rem .375rem; background: var(--control); }
  .spawn-planets { display: flex; align-items: baseline; gap: .5rem; margin-block-start: .375rem; font-size: max(12px, .875rem); line-height: 1.25rem; }
  .spawn-planets span, th { font-size: var(--type-small); line-height: 1rem; text-transform: uppercase; letter-spacing: .05em; color: var(--muted); }
  .spawn-planets span { flex: 0 0 5rem; }
  [data-enemy-nodes] { margin-block-start: .625rem; overflow-x: auto; border: 1px solid var(--border); border-radius: .5rem; }
  table { width: 100%; border-collapse: collapse; text-align: left; font-size: max(12px, .875rem); line-height: 1.25rem; }
  th { padding: .375rem .625rem; font-weight: 500; }
  td { padding: .25rem .625rem; border-top: 1px solid color-mix(in srgb, var(--border) 60%, transparent); }
  td:not(:nth-child(2), :nth-child(4)) { color: var(--muted); }
  :is(th,td):nth-child(4) { text-align: end; white-space: nowrap; font-variant-numeric: tabular-nums; }
  button { color: var(--accent); background: transparent; padding: 0; border: none; margin-block-start: .5rem; font-size: var(--type-small); }
</style>
