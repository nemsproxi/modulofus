<script lang="ts">
  import type { Crushed } from '../workshop'
  import { doubt } from './coef'
  import { ago, kamas, percent, signed } from './format'
  import ItemPic from './ItemPic.svelte'

  /** `sale` : le coût est ce que donnerait la vente de l'objet. */
  let { c, sale = false, open }: { c: Crushed; sale?: boolean; open: (id: number) => void } = $props()
  let gain = $derived(c.cost === null ? null : c.best - c.cost)
</script>

<button class="row go" aria-label={c.item.name} onclick={() => open(c.item.id)}><ItemPic icon={c.item.icon} size={26} /><span class="grow">{c.item.name}<br />
    <span class="mut">{c.coef ? `${percent(c.coef.value)} ${ago(c.coef.at)}` : 'coefficient inconnu'}{doubt(c) ? `, ${doubt(c)}` : ''}{c.focus ? `, focus ${c.focus}` : ''}</span></span>
  {#if c.trust !== 'unknown' && gain !== null}<span class="right"><b class={['num', { gain: gain > 0 && c.trust === 'fresh' }]}>{c.trust === 'old' ? '≈ ' : ''}{signed(gain)}</b><br /><span class="mut">{!sale ? 'par objet' : gain <= 0 ? 'à vendre' : c.trust === 'fresh' ? 'à briser' : 'à vérifier'}</span></span>
  {:else if c.breakEven !== null}<b class="num">dès {percent(c.breakEven)}</b>
  {:else}<span class="mut">{c.missing ? 'prix de runes ?' : 'prix ?'}</span>{/if}</button>

<style>
  .row { gap: 7px; min-height: 46px; line-height: 1.3; }
  .right { text-align: right; }
  b { font-size: 16px; font-weight: 600; }
  .gain { color: var(--ac); }
</style>
