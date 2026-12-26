<script lang="ts">
  import { type AppState, backend } from '../api'
  import type { Batch, Round } from '../workshop'
  import { pace } from './demand'
  import Few from './Few.svelte'
  import { kamas, signed } from './format'
  import Icon from './Icon.svelte'
  import Line from './Line.svelte'
  import { changes } from './live.svelte'
  import { offering } from './todo'

  /** `open` : ouverte, elle prend la place des idées. `ready` : il y a des idées. Demandée en même temps qu'elles, elle ne les pousse pas ensuite. */
  let { state: app, open = $bindable(false), ready }: { state: AppState; open?: boolean; ready: boolean } = $props()
  /** Fournée du jour : prête d'un clic, ses courses lancées d'un autre. Sans prix sûrs, elle propose de les revoir. */
  const live = changes()
  let batch = $state.raw<Batch | null>(null)
  let error = $state('')
  /** Une vente ou des prix à revoir en cours : la fournée ne les remplace pas, elle attend dans les courses. */
  let taken = $state(false)
  const rounding = async () => { const r = await backend.invoke<Round | null>('round_get'); return !!r && r.kind !== 'buy' }
  $effect(() => { void live.count; void rounding().then((on) => (taken = on)) })
  const lacks = { kamas: 'pas assez de kamas', room: 'assez à vendre déjà', profit: 'rien d\'assez rentable' }
  /** Le jeu prévient sans arrêt, et ce calcul lit toutes les recettes. */
  const EVERY = 5000
  let last = -EVERY
  $effect(() => {
    void live.count
    const ask = () => { last = performance.now(); void offering(app).then((offering) => backend.invoke<Batch>('craft_batch', { offering })).then((b) => (batch = b ?? null), () => (open = false)) }
    const wait = setTimeout(ask, Math.max(0, last + EVERY - performance.now()))
    return () => clearTimeout(wait)
  })
  // Plus rien à préparer : les idées reviennent.
  $effect(() => { if (open && batch && !batch.picks.length) open = false })
  const show = (tab: string) => backend.invoke('open_on', { id: 'craft', target: tab })
  let busy = false
  async function shop() {
    if (busy) return
    busy = true
    try { await order() } finally { busy = false }
  }
  async function order() {
    const start = batch!.outlay > 0 && !taken && !(await rounding())
    await backend.invoke('craft_add_basket', { items: batch!.picks.map((p) => [p.item.id, p.quantity]) })
    // La même fournée ne part pas deux fois.
    ;[open, batch] = [false, null]
    if (start) await backend.invoke('round_buy')
    live.bump()
    await show('shopping')
  }
  async function check() {
    error = ''
    try { await backend.invoke('round_check'); await show('review') } catch (e) { error = String(e).includes('Aucun prix à revoir') ? "Tout est vu, mais personne n'en vend pour l'instant" : String(e) }
  }
</script>

{#if !ready}<!-- Rien à préparer. -->
{:else if batch?.picks.length}
  <button class={['btn toggle', open ? 'wide' : 'main']} aria-expanded={open} onclick={() => (open = !open)}><Icon name="craft" />Fournée du jour<b>{signed(batch.profit)}</b>{#if open}<Icon name="close" />{/if}</button>
  {#if open}
    <section aria-label="Fournée du jour">
      <Few list={batch.picks} by={(p) => p.item.id}>
        {#snippet children(p)}
          <Line icon={p.item.icon} name={p.item.name} count={`×${kamas(p.quantity)}`} value={signed(p.profit)} good line={[pace(p.demand) || (!p.job && 'Pour essayer'), p.job && `${p.job[0]} niv. ${p.job[1]}`].filter(Boolean).join(', ')} run={() => show(String(p.item.id))} />
        {/snippet}
      </Few>
      <p class="sum"><b>Dépense</b><b class="num">{kamas(batch.outlay)}</b></p>
      <!-- Rien à acheter : la liste montre tout de suite quoi fabriquer. -->
      <button class="btn main" onclick={shop}>{#if !batch.outlay}<Icon name="craft" />Fabriquer{:else if taken}<Icon name="deals" />Mettre aux courses{:else}<Icon name="play" />Faire les courses{/if}</button>
    </section>
  {/if}
{:else if batch?.lack && batch.lack !== 'prices'}<p class="mut">Fournée du jour : {lacks[batch.lack]}</p>
{:else if batch}<button class="btn wide toggle" title="La fournée du jour demande des prix vus en HDV depuis moins d'un jour" onclick={check}><Icon name="craft" />Fournée du jour<span class="todo"><Icon name="review" />Revoir les prix</span></button>{/if}
{#if error}<p class="warn" role="alert">{error}</p>{/if}

<style>
  .todo { display: flex; align-items: center; gap: 6px; margin-left: auto; color: var(--ac); }
  .toggle { display: flex; justify-content: flex-start; align-items: center; gap: 10px; }
  .toggle b { margin-left: auto; color: inherit; font-variant-numeric: tabular-nums; }
  section { margin-bottom: 14px; }
</style>
