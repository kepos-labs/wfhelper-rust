<script>
  let { animals } = $props();

  const statuses = {
    STATUS_STASIS: 'En stase',
    STATUS_AVAILABLE: 'Disponible',
    STATUS_INCUBATING: 'En incubation',
    STATUS_IMPRINTING: 'Empreinte en cours',
  };
  const date = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'medium' });
  const size = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 });
</script>

{#snippet trait(value)}
  {#if value}
    {#if value.hex}<span class="swatch" style:background-color={value.hex} aria-hidden="true"></span>{/if}
    {value.label}
  {:else}
    <span class="missing">Non renseigné</span>
  {/if}
{/snippet}

<section class="pet-genetics" aria-label="Génétique des compagnons">
  <h2>Génétique des compagnons</h2>
  {#if animals.length === 0}<p>Aucun compagnon ou empreinte dans ce relevé.</p>{/if}
  {#each animals as animal}
    <details>
      <summary>{animal.name ?? animal.species_name} · {animal.imprint ? 'Empreinte' : 'Compagnon'}</summary>
      {#if animal.name}<p>{animal.species_name}</p>{/if}
      <dl>
        {#if animal.is_male != null}<dt>Sexe</dt><dd>{animal.is_male ? 'Mâle' : 'Femelle'}</dd>{/if}
        {#if animal.size != null}<dt>Taille</dt><dd>{size.format(animal.size)}</dd>{/if}
        {#if animal.status}<dt>État</dt><dd>{statuses[animal.status] ?? animal.status}</dd>{/if}
        {#if animal.is_puppy}<dt>Stade</dt><dd>Juvénile</dd>{/if}
        {#if animal.prints_remaining != null}<dt>Empreintes restantes</dt><dd>{animal.prints_remaining}</dd>{/if}
        {#if animal.hatch_ms != null}<dt>Éclosion</dt><dd>{date.format(animal.hatch_ms)}</dd>{/if}
      </dl>
      {#if animal.traits.length}
        <table aria-label="Traits génétiques">
          <thead><tr><th scope="col">Trait</th><th scope="col">Dominant</th><th scope="col">Récessif</th></tr></thead>
          <tbody>
            {#each animal.traits as row (row.kind)}
              <tr><th scope="row">{row.kind}</th><td>{@render trait(row.dominant)}</td><td>{@render trait(row.recessive)}</td></tr>
            {/each}
          </tbody>
        </table>
      {:else}
        <p>Traits génétiques non renseignés dans le relevé.</p>
      {/if}
    </details>
  {/each}
</section>

<style>
  .pet-genetics { margin-block: 1rem; }
  details { margin-block: .4rem; border: 1px solid var(--border); border-radius: .45rem; padding: .5rem .65rem; }
  summary { cursor: pointer; overflow-wrap: anywhere; }
  dl { display: grid; grid-template-columns: auto minmax(0, 1fr); gap: .25rem .7rem; }
  dd { margin: 0; overflow-wrap: anywhere; }
  table { width: 100%; margin-block: .3rem; border-collapse: collapse; }
  th, td { padding: .3rem; text-align: start; border-block-end: 1px solid var(--border); overflow-wrap: anywhere; }
  .swatch { display: inline-block; inline-size: .75rem; block-size: .75rem; border: 1px solid var(--border); border-radius: .2rem; }
  .missing { color: var(--muted); }
</style>
