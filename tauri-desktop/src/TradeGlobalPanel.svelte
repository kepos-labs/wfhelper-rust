<script>
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import TradeTopGlobal from './TradeTopGlobal.svelte';
  import WorldItemDialog from './WorldItemDialog.svelte';

  let { onSources } = $props();
  let doc = $state.raw(null);
  let busy = $state(true);
  let error = $state('');
  let references = $state.raw({});
  let art = $state.raw({});
  let detail = $state.raw(null);

  onMount(() => {
    let active = true;
    async function load() {
      try {
        const result = await invoke('top_traded');
        if (!active) return;
        doc = result;
        busy = false;
        if (!doc?.items?.length) return;
        // The global ranking is public. Resolve only its slugs locally, never
        // submit ledger entries, names or inventory data to the ranking service.
        const catalog = await invoke('inventory_market_values', {
          itemSlugs: doc.items.map(item => item.slug), refresh: false, includeStock: false,
        });
        if (!active) return;
        references = catalog?.references ?? {};
        art = catalog?.art ?? {};
      } catch {
        if (active && !doc) error = 'Classement mondial indisponible.';
      } finally {
        if (active) busy = false;
      }
    }
    void load();
    return () => { active = false; };
  });

  function canOpen(row) {
    return Object.hasOwn(references, row.slug) && references[row.slug].startsWith('/Lotus/');
  }

  function onOpen(row) {
    if (!canOpen(row)) return;
    const id = references[row.slug];
    detail = { id, name: row.name, image: art[id]?.image, fallbackImage: art[id]?.fallback_image };
  }
</script>

<TradeTopGlobal {doc} {busy} {error} {canOpen} {onOpen} />
{#if doc?.stale}<p role="status">Dernier classement en cache · mise à jour indisponible.</p>{/if}
{#if detail}
  <WorldItemDialog item={detail} {onSources} onClose={() => { detail = null; }} />
{/if}
