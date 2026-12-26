<script lang="ts">
  import type { AppState } from '../api'
  import type { Step } from '../workshop'
  import Few from './Few.svelte'
  import Line from './Line.svelte'
  import type { IconName } from './icons'
  import { changes } from './live.svelte'
  import { placeOf } from './modules'
  import { places, run, show, todo } from './todo'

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
    {#snippet children(s)}<div class="step" data-group={placeOf(places[s.kind])?.group.id}><Line icon={s.item.icon} {...show(s)} sign={places[s.kind] as IconName} good run={() => run(s, app)} /></div>{/snippet}
  </Few>
  {#if !steps.length}<p class="empty"><b>Rien d'urgent</b></p>{/if}
{/if}

<style>
  /* De la couleur du module où la ligne mène. */
  .step { --ac: var(--h); }
</style>
