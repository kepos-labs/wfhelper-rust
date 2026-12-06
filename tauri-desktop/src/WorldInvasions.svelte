<script>
  let { invasions = [] } = $props();
  const percent = new Intl.NumberFormat('fr-FR', { style: 'percent', maximumFractionDigits: 1 });
  const share = (value) => percent.format(value / 100);
</script>

{#if invasions.length}
  <div class="invasion-list">
    {#each invasions as invasion}
      {@const attacker = invasion.attacker ?? 'Attaquants'}
      {@const defender = invasion.defender ?? 'Défenseurs'}
      {@const progress = invasion.progress}
      {@const hasProgress = Number.isFinite(progress) && progress >= 0 && progress <= 100}
      <article>
        <h3>{invasion.name}</h3>
        {#if invasion.detail}<p>{invasion.detail}</p>{/if}
        <dl class="factions">
          <div data-faction={invasion.attackerKey ?? invasion.attacker}>
            <dt>{attacker}{hasProgress ? ' · ' + share(progress) : ''}</dt>
            <dd>{invasion.attackRewards?.join(' · ') || 'Aucune récompense indiquée'}</dd>
          </div>
          <div data-faction={invasion.defenderKey ?? invasion.defender}>
            <dt>{defender}{hasProgress ? ' · ' + share(100 - progress) : ''}</dt>
            <dd>{invasion.defendRewards?.join(' · ') || 'Aucune récompense indiquée'}</dd>
          </div>
        </dl>
        {#if hasProgress}
          <progress value={progress} max="100"
            data-attacker={invasion.attackerKey ?? invasion.attacker}
            data-defender={invasion.defenderKey ?? invasion.defender}
            aria-label={invasion.name + ' · ' + attacker + ' ' + share(progress) + ', ' + defender + ' ' + share(100 - progress)}>
          </progress>
        {:else}
          <p>Progression indisponible.</p>
        {/if}
      </article>
    {/each}
  </div>
{:else}
  <p>Aucune invasion active dans le relevé disponible.</p>
{/if}

<style>
  .invasion-list { display: grid; gap: .55rem; }
  article { padding: .65rem .8rem; border: 1px solid var(--border); border-radius: .55rem; background: var(--panel); }
  h3, p { margin: 0; }
  p { margin-block-start: .25rem; }
  .factions { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: .65rem; margin-block: .6rem; }
  .factions div:last-child { text-align: end; }
  dt { font-weight: 650; color: var(--faction, currentColor); }
  dd { margin: .25rem 0 0; overflow-wrap: anywhere; }
  [data-faction="Grineer"] { --faction: #f0a893; }
  [data-faction="Corpus"] { --faction: #7dc8ee; }
  [data-faction="Infested"] { --faction: #c1d979; }
  [data-attacker="Grineer"] { --fill: #f0a893; }
  [data-attacker="Corpus"] { --fill: #7dc8ee; }
  [data-attacker="Infested"] { --fill: #c1d979; }
  [data-defender="Grineer"] { --track: #f0a893; }
  [data-defender="Corpus"] { --track: #7dc8ee; }
  [data-defender="Infested"] { --track: #c1d979; }
  progress { display: block; inline-size: 100%; block-size: .35rem; appearance: none; border: 0; border-radius: .35rem; overflow: clip; background: var(--track, #697383); }
  progress::-webkit-progress-bar { background: transparent; }
  progress::-webkit-progress-value { background: var(--fill, var(--accent)); }
  progress::-moz-progress-bar { background: var(--fill, var(--accent)); }
</style>
