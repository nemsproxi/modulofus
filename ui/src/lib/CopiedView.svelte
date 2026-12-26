<script lang="ts">
  import type { Copied } from '../workshop'
  import { doubtful, missed, priceOf, resale } from './advice'
  import { kamas } from './format'
  import Icon from './Icon.svelte'
  import Notice from './Notice.svelte'

  let { copied: c }: { copied: Copied } = $props()
  let price = $derived(priceOf(c))
  let doubt = $derived(doubtful(c))
  let miss = $derived(missed(c))
</script>

{#if price !== null}
  <Notice tone={doubt ? 'doubt' : 'ok'} big={kamas(price)} count={c.lot === null ? '' : `×${kamas(c.lot)}`} line={doubt || resale(c)?.short || 'Copié'}>
    {#snippet sign()}<Icon name={doubt ? 'alert' : 'check'} />{/snippet}</Notice>
{:else}
  <Notice tone="no" big={miss[0]} line={miss[1]}>{#snippet sign()}<Icon name="close" />{/snippet}</Notice>
{/if}
