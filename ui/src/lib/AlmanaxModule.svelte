<script lang="ts">
  import { backend, type AppState } from '../api'
  import data from '../data/almanax.json'
  import type { Cost, Prefs, Purse } from '../workshop'
  import { almanaxDay, type Need, needs } from './almanax'
  import CopyName, { toast } from './CopyName.svelte'
  import CostHint from './CostHint.svelte'
  import type { Desk } from './desk'
  import { kamas } from './format'
  import Frame from './Frame.svelte'
  import ItemPic from './ItemPic.svelte'
  import { changes } from './live.svelte'
  import PriceEditor from './PriceEditor.svelte'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  const DAYS = 7
  const all = data.days as [string, number, string, number, string, string, number][]
  let costs = $state.raw<Record<string, Cost | null>>({})
  let seen = $state.raw<string[]>([])
  let offered = $state.raw<Desk['almanax']>({ day: '', done: [], away: [] })
  let stock = $state.raw<Record<string, number>>({})
  let loaded = $state(false)
  let choosing = $state(false)
  let whole = $state(false)
  let editing = $state<string | null>(null)
  // `live.count` avance chaque minute : la page change toute seule à minuit.
  let today = $derived((live.count, almanaxDay(new Date())))
  let start = $derived(all.findIndex((d) => d[0] === today))
  let shown = $derived(start < 0 ? [] : all.slice(start, start + DAYS))
  const long = (iso: string) => {
    const [y, m, d] = iso.split('-').map(Number)
    return new Date(y, m - 1, d).toLocaleDateString('fr-FR', { weekday: 'long', day: 'numeric', month: 'long' })
  }
  const short = (iso: string) => new Date(`${iso}T12:00:00`).toLocaleDateString('fr-FR', { weekday: 'short', day: 'numeric' })
  const end = new Date(`${all.at(-1)![0]}T12:00:00`).toLocaleDateString('fr-FR', { day: 'numeric', month: 'long', year: 'numeric' })

  /** Personnages connectés, puis ceux déjà rencontrés. */
  let names = $derived([...new Set([...app.accounts.flatMap((a) => a.name ?? []), ...app.settings.order, ...seen])].filter(Boolean))
  let team = $derived(names.filter((n) => !offered.away.includes(n)))
  let done = $derived(new Set(offered.day === today ? team.filter((n) => offered.done.includes(n)) : []))
  // Sans personnage connu, les quantités sont celles d'un seul.
  let heads = $derived(team.length || 1)
  let wanted = $derived(needs(shown.map((d, i) => ({ item: d[1], quantity: d[3], heads: i ? heads : heads - done.size })), stock))

  $effect(() => {
    void live.count
    void Promise.all([backend.invoke<Desk>('desk_get'), backend.invoke<Purse>('purse_get'), backend.invoke<Prefs>('craft_prefs')]).then(([d, o, p]) => {
      if (d?.almanax) offered = d.almanax
      seen = [...Object.keys(d?.captures ?? {}), ...(o?.hands ?? []).map((h) => h.name)]
      stock = p?.stock ?? {}
      loaded = true
    })
  })
  $effect(() => {
    void live.count
    const list = shown.map((d, i) => ({ date: d[0], item: d[1], count: wanted[i].missing })).filter((d) => d.count)
    let current = true
    // Pas de prix pour une quantité encore inconnue.
    if (loaded && list.length) void backend.invoke<(Cost | null)[]>('craft_costs', { items: list.map((d) => [d.item, d.count]) }).then((c) => {
      if (current) costs = Object.fromEntries(list.map((d, i) => [d.date, c?.[i] ?? null]))
    })
    return () => { current = false }
  })
  const known = (date: string) => !!costs[date] && !costs[date]!.missing
  const amount = (date: string) => (known(date) ? `${costs[date]!.estimated ? '≈ ' : ''}${kamas(costs[date]!.total)}` : 'prix ?')
  const offer = (character: string, on: boolean) => change({ offered: { character, day: today, on } })
  async function change(change: object) {
    await backend.invoke('desk_change', { change })
    live.bump()
  }
</script>

{#snippet price(date: string, name: string)}
  {let c = $derived(costs[date])}
  <button class={['price', { none: !c || c.missing > 0, old: c?.old || c?.suspicious }]} aria-label={`Prix de ${name}`} aria-expanded={editing === date}
    onclick={() => (editing = editing === date ? null : date)}>{amount(date)}</button>
{/snippet}
{#snippet count(date: string, quantity: number, w: Need)}
  {let parts = $derived([
    team.length > 1 && w.need && `${kamas(quantity)} chacun`,
    w.stock && w.missing && `${kamas(w.stock)} en stock, manque ${kamas(w.missing)}`,
  ].filter(Boolean).join(', '))}
  {#if parts}<p class="mut">{parts}</p>{/if}
{/snippet}

<Frame title="Almanax" state={app} pinned={app.settings.panels.almanax.pinned}>
  {#if shown.length}
    {let [[date, id, name, quantity, receiver, bonus, reward], w] = $derived([shown[0], wanted[0]])}
    <section aria-label="Aujourd'hui">
      <p class="mut" title={`Offrande à ${receiver}`}>Aujourd'hui</p>
      <div class="gift"><ItemPic {id} size={32} /><h2>{#if w.need}{kamas(w.need)} ×{' '}{/if}<CopyName {name} /></h2>
        {#if !w.need}<span class="tag">fait</span>{:else if !w.missing}<span class="tag">en stock</span>
        {:else}{#if costs[date]?.craft}<span class="tag">à crafter</span>{/if}{@render price(date, name)}{/if}</div>
      {@render count(date, quantity, w)}
      {#if editing === date && w.missing}{#if costs[date]}<CostHint cost={costs[date]!} />{/if}<PriceEditor {id} saved={live.bump} />{/if}
      {#if names.length === 1 && team.length}
        <div class="team"><label class="one"><input type="checkbox" aria-label={`Offrande faite : ${team[0]}`} checked={done.has(team[0])} onchange={(e) => offer(team[0], e.currentTarget.checked)} /><span>Offrande faite</span></label></div>
      {:else if names.length}
        <div class="head"><h3>{choosing ? "Qui fait l'Almanax ?" : `Offrande ${done.size}/${team.length}`}</h3>
          <button class="small-link" title="Choisir les personnages" aria-expanded={choosing} onclick={() => (choosing = !choosing)}>{choosing ? 'Terminé' : 'Équipe'}</button></div>
        <div class="team" role="group" aria-label={choosing ? "Qui fait l'Almanax" : 'Offrande faite'}>
          {#if choosing}
            {#each names as n (n)}<label><input type="checkbox" aria-label={`Compter ${n}`} checked={!offered.away.includes(n)}
                onchange={(e) => change({ almanaxFor: { character: n, on: e.currentTarget.checked } })} /><span>{n}</span></label>{/each}
          {:else}
            {#each team as n (n)}<label><input type="checkbox" aria-label={`Offrande faite : ${n}`} checked={done.has(n)}
                onchange={(e) => offer(n, e.currentTarget.checked)} /><span>{n}</span></label>{/each}
          {/if}
        </div>
      {/if}
      <button class={['bonus', { whole }]} aria-expanded={whole} title={bonus} onclick={() => (whole = !whole)}>{bonus}</button>
      {#if reward}<p class="mut">+{kamas(reward)} kamas{team.length > 1 ? ' chacun' : ''}</p>{/if}
    </section>
    <h3>Ensuite</h3>
    <ul>
      {#each shown.slice(1) as [date, id, name, quantity, receiver, bonus], i (date)}
        {let w = $derived(wanted[i + 1])}
        <li><details name="jour">
          <summary><span class="mut when">{i ? short(date) : 'Demain'}</span><span class="grow name">{name}</span>{#if w.missing}<span class={['num', { warn: !known(date) }]}>{amount(date)}</span>{:else}<span class="mut">en stock</span>{/if}</summary>
          <div class="day">
            <div class="gift"><span class="grow">{kamas(w.need)} × <CopyName {name} /></span>{#if w.missing}{#if costs[date]?.craft}<span class="tag">à crafter</span>{/if}{@render price(date, name)}{/if}</div>
            {@render count(date, quantity, w)}
            {#if editing === date && w.missing}{#if costs[date]}<CostHint cost={costs[date]!} />{/if}<PriceEditor {id} saved={live.bump} />{/if}
            <p class="mut">{long(date)}, {receiver}</p>
            <p>{bonus}</p>
          </div>
        </details></li>
      {/each}
    </ul>
  {:else}<p class="warn">L'Almanax fourni avec cette version de ModuloFus s'arrête au {end}. Installe une version plus récente.</p>{/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  p { margin: 4px 0; }
  ul { list-style: none; margin: 0; padding: 0; }
  .gift { display: flex; flex-wrap: wrap; align-items: center; justify-content: flex-end; gap: 2px 8px; }
  h2, .gift .grow { flex: 1 1 150px; }
  h2 { margin: 0; font-size: 18px; font-weight: 600; line-height: 1.25; }
  section .price { font-size: 18px; font-weight: 600; }
  .bonus { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; margin: 6px 0; line-height: 1.4; }
  .bonus.whole { display: block; }
  .team { display: grid; grid-template-columns: 1fr 1fr; gap: 2px; margin: 4px 0 8px; }
  .team label { display: flex; align-items: center; gap: 8px; min-height: 36px; padding: 0 10px; background: var(--field); cursor: pointer; transition: background .12s, color .12s; }
  .team label:hover { background: var(--lift); }
  .team label:has(:checked) { background: var(--h); color: var(--hink); font-weight: 600; }
  /* Sur la case colorée, la coche s'inverse. */
  .team input { accent-color: var(--hink); }
  .team span, .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .one { grid-column: 1 / -1; }
  li { border-top: 1px solid var(--line); }
  .when { flex: none; width: 52px; }
  .name { overflow-wrap: normal; }
  summary .warn { padding: 0; }
  .day { padding: 0 0 8px 18px; animation: arrive .16s ease-out; }
</style>
