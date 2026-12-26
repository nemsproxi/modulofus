<script lang="ts">
  import { backend } from '../api'
  import type { AwayLot, AwayView, Back } from '../workshop'
  import { seen } from './away'
  import Few from './Few.svelte'
  import { ago, kamas, plural } from './format'
  import Icon from './Icon.svelte'
  import ItemPic from './ItemPic.svelte'
  import Line from './Line.svelte'
  import { changes } from './live.svelte'
  import { asleep } from './shell.svelte'

  /** Ce qui a quitté l'HDV pendant l'absence de chaque personnage. Lu, un bilan disparaît dès qu'il est refermé. */
  const live = changes()
  let view = $state.raw<AwayView>({ list: [], names: {} })
  $effect(() => {
    void live.count
    void backend.invoke<AwayView>('away_get').then((v) => { if (v) view = { list: v.list, names: { ...view.names, ...v.names } } })
  })
  $effect(() => { if (view.list.length && !asleep()) seen(view) })
  /** Bilan ouvert : le moteur l'a déjà oublié. */
  let reading = $state.raw<Back | null>(null)
  let opened = $state<string | number | null>(null)
  /** Il garde sa place dans la liste. */
  let at = 0
  let list = $derived.by(() => {
    const others = view.list.filter((b) => b.name !== reading?.name)
    return reading ? [...others.slice(0, at), reading, ...others.slice(at)] : others
  })
  $effect(() => {
    if (opened === (reading?.name ?? null)) return
    at = Math.max(0, list.findIndex((b) => b.name === opened))
    reading = view.list.find((b) => b.name === opened) ?? null
    if (!reading) return
    view = { ...view, list: view.list.filter((b) => b !== reading) }
    void backend.invoke('away_read', { name: reading.name, until: reading.until })
  })
  const gone = (b: Back) => [b.sold && `${plural(b.sold, 'lot')} ${b.guessed ? 'parti' : 'vendu'}${b.sold > 1 ? 's' : ''}`, b.unsold && `${plural(b.unsold, 'revenu')}`].filter(Boolean).join(', ')
  /** Tous les personnages ensemble, seulement s'il y en a plusieurs. */
  let total = $derived(list.length > 1 ? list.reduce((n, b) => n + b.earned, 0) : 0)
  const name = (l: AwayLot) => view.names[l.item] ?? `Objet ${l.item}`
  const size = (l: AwayLot) => (l.ids.length > 1 ? `${kamas(l.ids.length)} × ${kamas(l.quantity)}` : l.quantity > 1 ? `×${kamas(l.quantity)}` : '')
  async function mine(lot: AwayLot) {
    await backend.invoke('trades_change', { change: { notSold: lot.ids[0] } })
    const lots = reading!.lots.map((l) => (l === lot ? { ...l, ids: l.ids.slice(1) } : l)).filter((l) => l.ids.length)
    reading = { ...reading!, lots, earned: reading!.earned - lot.price, sold: reading!.sold - 1, guessed: lots.some((l) => l.guessed) }
    live.bump()
  }
</script>

{#if list.length}
  <section>
    <div class="head"><h3>Pendant ton absence</h3>{#if total}<b class="num">{list.some((b) => b.guessed) ? '≈ ' : ''}{kamas(total)}</b>{/if}</div>
    {#each list as b (b.name)}
      <Line key={b.name} bind:opened id={b.lots[0]?.item} name={b.name} value={b.earned ? `${b.guessed ? '≈ ' : ''}${kamas(b.earned)}` : ''} good line={gone(b)}>
        <p class="mut">Dernière fois {ago(b.since)}</p>
        <Few list={b.lots} most={5} by={(l) => l.ids[0]}>
          {#snippet children(l)}
            <div class="lot"><ItemPic id={l.item} size={22} /><span class="cut">{name(l)}</span><span class="mut">{size(l)}</span>
              <span class="grow"></span>
              {#if l.sold}<span class="num">{kamas(l.price * l.ids.length)}</span>{:else}<span class="mut">revenu</span>{/if}
              {#if l.guessed}<button class="x" title="Je l'avais repris" aria-label={`Je l'avais repris : ${name(l)}`} onclick={() => mine(l)}><Icon name="out" /></button>{/if}</div>
          {/snippet}
        </Few>
      </Line>
    {/each}
  </section>
{/if}

<style>
  section { margin-bottom: 12px; }
  .head { margin: 0; }
  h3 { margin-top: 0; }
  .head b { font-weight: 600; }
  p { margin: 0; }
  .lot { display: flex; align-items: center; gap: 6px; min-height: 32px; }
  .lot > .mut, .num, .x { flex: none; }
</style>
