<script>
  let { tier, icon, compact = false } = $props();
</script>

<strong class="fissure-tier" data-tier={tier?.toLowerCase()} class:compact>
  {#if icon}<img src={icon} alt="" />{/if}
  {tier}
</strong>

<style>
  .fissure-tier {
    display: inline-flex; align-items: center; gap: .25rem;
    min-inline-size: 5rem; border-radius: .4rem; padding: .125rem .5rem;
    font-size: var(--type-small); line-height: 1rem; text-transform: uppercase; letter-spacing: .06em;
    background: color-mix(in srgb, currentColor var(--tint, 12%), transparent);
  }
  .compact {
    display: block; flex: 0 0 3rem; padding: 0; text-align: center;
    text-transform: none; letter-spacing: normal; border-radius: .25rem;
  }
  img { inline-size: .875rem; block-size: .875rem; object-fit: contain; }
  [data-tier=lith] { color: var(--success); }
  [data-tier=meso] { color: light-dark(#555561, #9a9aa0); --tint: 18%; }
  [data-tier=neo] { color: light-dark(#434b60, #c0c5d0); }
  [data-tier=axi] { color: var(--warning); }
  [data-tier=requiem] { color: light-dark(#aa2121, #ef4444); --tint: 14%; }
  [data-tier=omnia] { color: light-dark(#006a60, #2dd4bf); }
</style>
