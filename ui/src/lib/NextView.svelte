<script lang="ts">
  import type { Notice } from '../workshop'
  import { kamas } from './format'
  import { piles } from './round'

  /** Le nom suivant d'une tournée vient d'être copié. */
  let { next }: { next: Notice } = $props()
  let leg = $derived(next.leg)
</script>

<div class="next">
  {#if leg}<b><span class="cut">{leg.item.name}</span><small>×{kamas(leg.quantity)}</small></b><span class="cut">{piles(leg)}</span>
  {:else}<b>Tournée finie</b>{/if}
</div>

<style>
  .next { height: 58px; display: flex; flex-direction: column; justify-content: center; padding: 0 12px; background: var(--bg); color: var(--ink); border: 1px solid var(--frame); border-left: 5px solid #f0c24b; overflow: hidden; animation: pop .12s ease-out; }
  b { display: flex; align-items: baseline; gap: 6px; font-size: 16px; font-weight: 600; line-height: 1.25; }
  small { flex: none; font-size: 14px; }
  .next > span { font-size: 13px; line-height: 1.25; }
  @keyframes pop { from { opacity: 0; transform: translateY(-4px); } }
</style>
