<script>
  import { invoke } from '@tauri-apps/api/core';
  import RelicImage from './RelicImage.svelte';
  import { remaining } from './worldDisplay.js';

  let { rotations, now } = $props();
  const number = new Intl.NumberFormat('fr-FR');
  const elements = {
    Impact: 'Impact', Puncture: 'Perforation', Slash: 'Tranchant', Heat: 'Feu',
    Cold: 'Glace', Electricity: 'Électricité', Toxin: 'Poison', Blast: 'Explosif',
    Corrosive: 'Corrosif', Gas: 'Gaz', Magnetic: 'Magnétique', Radiation: 'Radiation', Viral: 'Viral',
  };
  const sellers = [
    { id: 'coda', name: 'Eleanor · Armes Coda', cost: '10 Cellules Cardiaques Vivantes' },
    { id: 'tenet', name: 'Ergo Glast · Armes Principe', cost: '40 Holo-Clefs Corrompues' },
  ];
  let error = $state('');

  async function openWiki(page) {
    error = '';
    try { await invoke('wiki_open_page', { page }); }
    catch { error = 'Impossible d’ouvrir la fiche du Wiki.'; }
  }
</script>

{#each sellers as seller (seller.id)}
  {@const rotation = rotations?.[seller.id]}
  <section class="vendor" aria-labelledby={'adversary-vendor-' + seller.id}>
    <h2 id={'adversary-vendor-' + seller.id}>{seller.name}</h2>
    {#if rotation?.end > now}
      <p>{rotation.batch ? 'Lot ' + rotation.batch + ' · ' : ''}Rotation dans {remaining(rotation.end, now)} · {seller.cost} par arme</p>
      <ul class="weapons">
        {#each rotation.weapons as weapon (weapon.id)}
          <li>
            <button type="button" class="weapon" onclick={() => openWiki(weapon.wikiName)} aria-label={'Wiki · ' + weapon.name}>
              <span class="weapon-image"><RelicImage image={weapon.image} fallback={weapon.fallbackImage} size={48} /></span>
              <span class="weapon-name">{weapon.name}</span>
              {#if weapon.owned === true}<span class="owned">Possédée</span>{/if}
              {#if weapon.bonus != null}
                <span class="weapon-bonus" class:strong={weapon.bonus >= 40}>
                  {elements[weapon.element] ?? weapon.element} · {number.format(weapon.bonus)} %
                </span>
              {:else}<span class="weapon-bonus unavailable">Bonus indisponible</span>{/if}
            </button>
          </li>
        {/each}
      </ul>
      {#if rotation.weapons.some(weapon => weapon.bonus != null)}
        <p>Les bonus sont relevés par la communauté.</p>
      {/if}
    {:else}
      <p>Chargement de la rotation…</p>
    {/if}
  </section>
{/each}
{#if error}<p role="status">{error}</p>{/if}

<style>
  .vendor { margin-block: 1.25rem; }
  .weapons { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 8.5rem), 1fr)); gap: .55rem; margin-block: .65rem; padding: 0; list-style: none; }
  .weapon { box-sizing: border-box; inline-size: 100%; block-size: 100%; min-block-size: 7.6rem; padding: .5rem; display: flex; flex-direction: column; gap: .2rem; align-items: center; justify-content: center; }
  .weapon-image { display: grid; place-items: center; min-block-size: 48px; }
  .weapon-name { font-weight: 600; }
  .weapon-bonus, .owned { font-size: .85em; }
  .weapon-bonus.strong { color: var(--accent); }
  .weapon-bonus.unavailable { color: var(--muted); }
</style>
