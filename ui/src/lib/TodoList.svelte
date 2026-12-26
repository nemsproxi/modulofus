<script lang="ts">
  import type { AppState } from '../api'
  import type { Step } from '../workshop'
  import Few from './Few.svelte'
  import Line from './Line.svelte'
  import { changes } from './live.svelte'
  import { run, show, todo } from './todo'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  /** Le jeu prévient sans arrêt, et ce classement lit toutes les recettes. */
  const EVERY = 5000
  let last = -EVERY
  let steps = $state.raw<Step[] | null>(null)
  let error = $state('')
  $effect(() => {
    void live.count
    const ask = () => { last = performance.now(); void todo(app).then((s) => { steps = s; error = '' }, (e) => (error = String(e))) }
    const wait = setTimeout(ask, Math.max(0, last + EVERY - performance.now()))
    return () => clearTimeout(wait)
  })
</script>

{#if error}<p class="warn" role="alert">{error}</p>
{:else if steps}
  <Few list={steps} most={5} by={(s) => s.kind}>
    {#snippet children(s)}<Line icon={s.item.icon} {...show(s)} good run={() => run(s)} />{/snippet}
  </Few>
  {#if !steps.length}<p class="empty"><b>Rien d'urgent</b></p>{/if}
{/if}
