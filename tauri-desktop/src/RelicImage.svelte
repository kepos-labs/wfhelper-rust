<script>
  let { image, fallback = null, size } = $props();
  let failed = $state(null);
  let fallbackFailed = $state(null);
  const active = $derived(image && failed !== image
    ? image
    : fallback && fallback !== image && fallbackFailed !== fallback ? fallback : null);
</script>

{#if active}
  <img src={active} alt="" width={size} height={size} loading="lazy" decoding="async"
    onerror={(event) => {
      const source = event.currentTarget.getAttribute('src');
      if (source === image) failed = source;
      else if (source === fallback) fallbackFailed = source;
    }} />
{/if}

<style>
  img { object-fit: contain; }
</style>
