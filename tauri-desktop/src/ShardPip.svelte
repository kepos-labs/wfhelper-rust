<script module>
  const shardColors = {
    crimson: 'Écarlate', amber: 'Ambre', azure: 'Azur',
    emerald: 'Émeraude', topaz: 'Topaze', violet: 'Violet',
  };
  export const shardLabel = (kind, tauforged) => `${shardColors[kind] ?? 'Couleur inconnue'}${tauforged ? ' · Tauforgé' : ''}`;
</script>

<script>
  import RelicImage from './RelicImage.svelte';
  let { stock, shard } = $props();
</script>

  <span class="shard-pip" data-kind={shard.kind ?? 'unknown'} data-archon-pip={shard.kind ?? 'unknown'}
    data-archon-tau={shard.tauforged ? 'true' : null} title={shardLabel(shard.kind, shard.tauforged)}>
    <RelicImage image={stock?.image} fallback={stock?.fallback_image} size={16} />
  </span>

<style>
  .shard-pip { display: inline-flex; flex: none; }
  .shard-pip :global(img) { filter: drop-shadow(0 0 1px rgb(10 14 23 / .85)); }
  .shard-pip:not(:has(:global(img))) {
    inline-size: 16px; block-size: 16px; border-radius: 50%;
    background: color-mix(in oklab, var(--shard-hue, var(--muted)) 72%, transparent);
    border: 1px solid color-mix(in oklab, var(--shard-hue, var(--muted)) 55%, transparent);
    box-shadow: 0 0 0 1px rgb(10 14 23 / .4);
  }
  .shard-pip[data-archon-tau=true]:not(:has(:global(img))) {
    inline-size: 15px; block-size: 15px; border-radius: 1px; transform: rotate(45deg);
    background: var(--shard-hue, var(--muted)); border-color: color-mix(in oklab, var(--shard-hue, white) 45%, white);
  }
  .shard-pip[data-kind=unknown]:not(:has(:global(img))) {
    background: var(--muted); border-color: color-mix(in oklab, var(--muted) 60%, white);
  }
  .shard-pip[data-kind=crimson] { --shard-hue: #e2465b; }
  .shard-pip[data-kind=amber] { --shard-hue: #e8a63a; }
  .shard-pip[data-kind=azure] { --shard-hue: #3f9ee0; }
  .shard-pip[data-kind=emerald] { --shard-hue: #3fc489; }
  .shard-pip[data-kind=topaz] { --shard-hue: #ef8a3c; }
  .shard-pip[data-kind=violet] { --shard-hue: #a271e6; }
</style>
