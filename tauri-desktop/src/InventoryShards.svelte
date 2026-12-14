<script>
  import ShardPip, { shardLabel } from './ShardPip.svelte';
  let { copies, detailed = false } = $props();
</script>

{#each copies as copy, index}
  <span class="shard-copy" class:detailed data-archon-pips>
    {#if copies.length > 1 || detailed}<span>#{index + 1}</span>{/if}
    {#each copy.slots as shard, slot}
      {#if shard}
        <span class="shard" title={shard.effect ?? ''}>
          <ShardPip {shard} stock={shard.stock} />
          {#if detailed}
            {slot + 1}. {shardLabel(shard.kind, shard.tauforged)}
            {#if shard.effect} · {shard.effect}{/if}
          {/if}
        </span>
      {:else if detailed}
        <span>{slot + 1}. Vide</span>
      {/if}
    {/each}
  </span>
{/each}

<style>
  .shard-copy, .shard { display: flex; align-items: center; flex-wrap: wrap; gap: .4rem; }
  .shard-copy.detailed { border-top: 1px solid var(--border); padding-block: .4rem; gap: .5rem 1rem; }
  .shard-copy { margin-block: .2rem; color: var(--muted); font-size: var(--type-small); }
</style>
