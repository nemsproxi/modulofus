<script lang="ts">
  import type { After } from './after.svelte'
  import Icon from './Icon.svelte'

  /** Ce qui vient de finir, et la suite : une ligne, un bouton. */
  let { next }: { next: After } = $props()
  let error = $state('')
  async function go() {
    error = ''
    try { await next.run() } catch (e) { error = String(e) }
  }
</script>

<button class="btn wide" onclick={go}><Icon name="check" />{next.done}{' '}<span><Icon name={next.icon} />{next.name}</span></button>
{#if error}<p class="warn" role="alert">{error}</p>{/if}

<style>
  .btn { justify-content: flex-start; min-height: 42px; }
  span { display: flex; align-items: center; gap: 6px; margin-left: auto; color: var(--ac); font-weight: 600; }
</style>
