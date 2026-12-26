<script lang="ts">
  import type { Crushed } from '../workshop'
  import { doubt } from './coef'
  import { ago, kamas, percent, signed } from './format'

  /** `sale` : le coût est ce que donnerait la vente de l'objet. */
  let { c, sale = false, open }: { c: Crushed; sale?: boolean; open: (id: number) => void } = $props()
  let gain = $derived(c.cost === null ? null : c.best - c.cost)
</script>

<div class="row"><span class="grow text"><button class="link" onclick={() => open(c.item.id)}>{c.item.name}</button><br />
    <span class="mut">{c.coef ? `${percent(c.coef.value)} ${ago(c.coef.at)}` : 'coefficient inconnu'}{doubt(c) ? `, ${doubt(c)}` : ''}{c.focus ? `, focus ${c.focus}` : ''}</span></span>
  {#if c.trust !== 'unknown' && gain !== null}<span class={['num', { gain: gain > 0 && c.trust === 'fresh' }]}>{c.trust === 'old' ? '≈ ' : ''}{signed(gain)}<br /><span class="mut">{sale ? 'plutôt que vendre' : 'par objet'}</span></span>
  {:else if c.breakEven !== null}<span class="num">dès {percent(c.breakEven)}</span>
  {:else}<span class="mut">{c.missing ? 'prix de runes ?' : 'prix ?'}</span>{/if}</div>

<style>
  .text { padding: 4px 0; }
  .num { text-align: right; }
  .gain { color: var(--ac); }
</style>
