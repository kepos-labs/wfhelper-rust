<script>
  let { label, value, options, onChange } = $props();
</script>

<div class="eras" role="group" aria-label={label}>
  {#each options as [option, text] (option)}
    <button type="button" aria-pressed={value === option} onclick={() => onChange(option)}>{text}</button>
  {/each}
</div>
