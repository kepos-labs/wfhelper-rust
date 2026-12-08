<script>
  import { invoke } from '@tauri-apps/api/core';
  import { tick } from 'svelte';
  import RelicImage from './RelicImage.svelte';
  import { remaining } from './worldDisplay.js';

  let { rotations, now, onEquipment, onItem, sellerId = null } = $props();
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
  const displayedSellers = $derived(sellerId ? sellers.filter(seller => seller.id === sellerId) : sellers);
  let error = $state('');
  let dialog = $state();
  let selected = $state.raw(null);
  const liveWeapon = $derived(selected && rotations?.[selected.seller.id]?.end > now
    ? rotations[selected.seller.id].weapons.find(weapon => weapon.id === selected.weapon.id)
    : null);

  async function showWeapon(seller, weapon, end) {
    if (onItem) {
      onItem({ ...weapon, masterable: true, vendorOffer: {
        name: seller.name, cost: seller.cost, bonus: weapon.bonus, element: bonusLabel(weapon), end,
      } });
      return;
    }
    selected = { seller, weapon };
    error = '';
    await tick();
    if (!dialog?.isConnected || dialog.open) return;
    dialog.showModal();
  }

  async function openWiki(page) {
    error = '';
    try { await invoke('wiki_open_page', { page }); }
    catch {
      if (selected?.weapon.wikiName === page) error = 'Impossible d’ouvrir la fiche du Wiki.';
    }
  }

  function showMastery(weapon) {
    dialog.close();
    onEquipment({ id: weapon.id, name: weapon.name });
  }

  const bonusLabel = weapon => elements[weapon.element] ?? weapon.element;
  const ownedLabel = value => value == null ? 'Inventaire indisponible' : value ? 'Possédée' : 'Non possédée';
</script>

{#each displayedSellers as seller (seller.id)}
  {@const rotation = rotations?.[seller.id]}
  <section class="vendor" class:embedded={sellerId !== null} aria-label={seller.name}>
    {#if !sellerId}<h2>{seller.name}</h2>{/if}
    {#if rotation?.end > now}
      <p>{rotation.batch ? 'Lot ' + rotation.batch + ' · ' : ''}Rotation dans {remaining(rotation.end, now)} · {seller.cost} par arme</p>
      <ul class="weapons">
        {#each rotation.weapons as weapon (weapon.id)}
          <li>
            <button type="button" class="weapon" onclick={() => showWeapon(seller, weapon, rotation.end)}
              aria-haspopup="dialog" aria-label={'Voir la fiche de ' + weapon.name}>
              <span class="weapon-image"><RelicImage image={weapon.image} fallback={weapon.fallbackImage} size={48} /></span>
              <span class="weapon-name">{weapon.name}</span>
              {#if weapon.owned === true}<span class="owned">Possédée</span>{/if}
              {#if weapon.bonus != null}
                <span class="weapon-bonus" class:strong={weapon.bonus >= 40}>
                  {bonusLabel(weapon)} · {number.format(weapon.bonus)} %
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

<dialog bind:this={dialog} aria-labelledby="adversary-weapon-title" onclose={() => { selected = null; }}>
  {#if selected}
    <header>
      <h1 id="adversary-weapon-title">{selected.weapon.name}</h1>
      <form method="dialog"><button>Fermer</button></form>
    </header>
    <RelicImage image={selected.weapon.image} fallback={selected.weapon.fallbackImage} size={80} />
    <dl>
      <div><dt>Vendeur</dt><dd>{selected.seller.name}</dd></div>
      <div><dt>Prix</dt><dd>{selected.seller.cost}</dd></div>
      {#if liveWeapon}
        <div><dt>Inventaire</dt><dd>{ownedLabel(liveWeapon.owned)}</dd></div>
        <div><dt>Bonus de la rotation</dt><dd>{liveWeapon.bonus == null
          ? 'Indisponible' : bonusLabel(liveWeapon) + ' · ' + number.format(liveWeapon.bonus) + ' %'}</dd></div>
      {:else}
        <div><dt>Rotation</dt><dd>Cette offre n’est plus confirmée.</dd></div>
      {/if}
    </dl>
    <footer>
      {#if onEquipment}
        <button type="button" onclick={() => showMastery(selected.weapon)}>Fiche de maîtrise</button>
      {/if}
      <button type="button" onclick={() => openWiki(selected.weapon.wikiName)}>Ouvrir le Wiki</button>
    </footer>
    {#if error}<p role="status">{error}</p>{/if}
  {:else}
    <h1 id="adversary-weapon-title">Arme du vendeur</h1>
  {/if}
</dialog>

<style>
  .vendor { margin-block: 1.25rem; }
  .vendor.embedded, .vendor.embedded p { margin-block: .35rem; }
  .weapons { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 8.5rem), 1fr)); gap: .55rem; margin-block: .65rem; padding: 0; list-style: none; }
  .weapon { box-sizing: border-box; inline-size: 100%; block-size: 100%; min-block-size: 7.6rem; padding: .5rem; display: flex; flex-direction: column; gap: .2rem; align-items: center; justify-content: center; }
  .weapon-image { display: grid; place-items: center; min-block-size: 48px; }
  .weapon-name { font-weight: 600; }
  .weapon-bonus, .owned { font-size: .85em; }
  .weapon-bonus.strong { color: var(--accent); }
  .weapon-bonus.unavailable { color: var(--muted); }
  dialog { box-sizing: border-box; inline-size: min(91vw, 29rem); border: 1px solid var(--border); border-radius: .65rem; background: var(--panel); color: inherit; }
  dialog:modal { overscroll-behavior: contain; }
  dialog::backdrop { background: rgb(0 0 0 / .55); overflow: hidden; overscroll-behavior: contain; }
  dialog header, dialog footer { display: flex; flex-wrap: wrap; align-items: center; gap: .55rem; }
  dialog header { justify-content: space-between; }
  dialog h1 { font-size: 1.25rem; margin-block: .2rem .55rem; }
  dialog dl { display: grid; gap: .5rem; }
  dialog dt { color: var(--muted); }
  dialog dd { margin-inline-start: 0; }
</style>
