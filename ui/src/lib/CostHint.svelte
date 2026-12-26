<script lang="ts">
  import type { Cost } from '../workshop'
  import { kamas, lots } from './format'

  let { cost }: { cost: Cost } = $props()
  let hints = $derived([
    cost.lots.some(([size]) => size > 1) && `lots : ${lots(cost.lots)}`,
    cost.surplus > 0 && `${kamas(cost.surplus)} en trop`,
    cost.uncompared && !cost.craft && 'craft non comparé, il manque des prix',
    cost.blocked && 'moins cher à crafter, mais pas avec tes métiers',
  ].filter(Boolean))
</script>

{#if hints.length}<p class="mut">{hints.join(', ')}</p>{/if}

<style>p { margin: 4px 0; }</style>
