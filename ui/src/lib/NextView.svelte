<script lang="ts">
  import type { Notice as News } from '../workshop'
  import Icon from './Icon.svelte'
  import ItemPic from './ItemPic.svelte'
  import Notice from './Notice.svelte'
  import { piles, said } from './round'

  /** Le nom suivant d'une tournée vient d'être copié. */
  let { next }: { next: News } = $props()
  let leg = $derived(next.leg)
</script>

{#if leg}
  <Notice tone="next" big={leg.item.name} line={leg.lots.length ? `${next.who ? `${next.who} : ` : ''}${piles(leg, true)}` : 'Prix à revoir'}>{#snippet sign()}<ItemPic icon={leg.item.icon} size={38} />{/snippet}</Notice>
{:else}
  <Notice tone="ok" big={next.kind ? said[next.kind] : 'Tournée finie'} line={next.next ? `À fabriquer : ${next.next.name}` : ''}>{#snippet sign()}<Icon name="check" />{/snippet}</Notice>
{/if}
