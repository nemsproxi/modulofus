<script lang="ts">
  import type { Glance } from '../workshop'
  import { ago, kamas } from './format'

  let { glance: g }: { glance: Glance } = $props()
  let price = $derived(g.market ?? g.average)
  let craftWins = $derived(g.craft !== null && (price === null || g.craft < price))
  let buyWins = $derived(g.craft !== null && price !== null && price < g.craft)
</script>

<div class="glance">
  {#if g.craftable}
    <p class={{ best: craftWins }}><span>Craft</span>
      {#if g.craft !== null}<b>{g.craftEstimated ? '≈ ' : ''}{kamas(g.craft)}</b>
      {:else}<span class="mut">{g.missing} prix à voir</span>{/if}</p>
  {/if}
  <p class={{ best: buyWins }}>
    {#if g.market !== null}<span>HDV</span> <b>{kamas(g.market)}</b> <span class="mut">{ago(g.marketAt!)}</span>
    {:else if g.average !== null}<span>Moyen</span> <b>{kamas(g.average)}</b>
    {:else}<span class="mut">Prix pas encore vu</span>{/if}</p>
</div>

<style>
  .glance { height: 58px; display: grid; align-content: center; padding: 0 10px; background: var(--bg); border: 1px solid var(--edge); overflow: hidden; }
  p { display: flex; align-items: baseline; gap: 8px; margin: 0; line-height: 24px; white-space: nowrap; }
  p > span:first-child { min-width: 44px; color: var(--mut); }
  b { font-variant-numeric: tabular-nums; }
  .best b { color: var(--ac); }
  .mut { font-size: 12px; }
</style>
