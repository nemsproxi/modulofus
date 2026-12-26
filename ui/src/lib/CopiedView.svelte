<script lang="ts">
  import type { Copied } from '../workshop'
  import { lotOf, doubtful, priceOf, resale, whyNot } from './advice'
  import { kamas } from './format'

  let { copied: c }: { copied: Copied } = $props()
  let price = $derived(priceOf(c))
  let own = $derived(resale(c))
  let doubt = $derived(doubtful(c))
</script>

<div class={['copied', { no: price === null, doubt }]}>
  {#if price !== null && doubt}<b>{kamas(price)} copié <small>× {kamas(c.lot!)}</small></b><span>{doubt}</span>
  {:else if price !== null && own}<b>{kamas(price)} copié <small>× {kamas(c.lot!)}</small></b><span>{own.short}</span>
  {:else if price !== null}<b>{kamas(price)} copié</b><span>{lotOf(c)}</span>
  {:else}<b>Rien de copié</b><span class="cut">{whyNot(c)}{c.unknown ? ` : ${c.name}` : ''}</span>{/if}
</div>

<style>
  .copied { height: 58px; display: flex; flex-direction: column; justify-content: center; padding: 0 12px; background: #f0c24b; color: #15181d; border: 1px solid var(--frame); overflow: hidden; animation: pop .12s ease-out; }
  .doubt { background: #f08a4b; }
  .cut { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .no { background: var(--bg); color: var(--ink); }
  b { font-size: 18px; font-weight: 600; line-height: 1.2; white-space: nowrap; }
  .no b { font-size: 14px; }
  small { font-size: 14px; font-weight: 400; }
  span { font-size: 13px; line-height: 1.2; }
  @keyframes pop { from { opacity: 0; transform: translateY(-4px); } }
</style>
