<script lang="ts">
  import { backend, type AppState } from '../api'
  import data from '../data/almanax.json'
  import type { Cost, Prefs, Purse } from '../workshop'
  import { almanaxDay, needs } from './almanax'
  import CopyName, { toast } from './CopyName.svelte'
  import CostHint from './CostHint.svelte'
  import type { Desk } from './desk'
  import { kamas } from './format'
  import Frame from './Frame.svelte'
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
  let editing = $state<string | null>(null)
  // `live.count` avance chaque minute : la page change toute seule à minuit.
  let today = $derived((live.count, almanaxDay(new Date())))
  let start = $derived(all.findIndex((d) => d[0] === today))
  let shown = $derived(start < 0 ? [] : all.slice(start, start + DAYS))
  const long = (iso: string) => {
    const [y, m, d] = iso.split('-').map(Number)
    return new Date(y, m - 1, d).toLocaleDateString('fr-FR', { weekday: 'long', day: 'numeric', month: 'long' })
  }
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
  const offer = (character: string, on: boolean) => change({ offered: { character, day: today, on } })
  async function change(change: object) {
    await backend.invoke('desk_change', { change })
    live.bump()
  }
</script>

{#snippet price(date: string, name: string)}
  {let c = $derived(costs[date])}
  <button class={['price', { none: !c || c.missing > 0, old: c?.old || c?.suspicious }]} aria-label={`Prix de ${name}`}
    onclick={() => (editing = editing === date ? null : date)}>{c && !c.missing ? `${c.estimated ? '≈ ' : ''}${kamas(c.total)}` : 'prix ?'}</button>
{/snippet}

<Frame title="Almanax" state={app} pinned={app.settings.panels.almanax.pinned}>
  {#if shown.length}
    <ul>
      {#each shown as [date, id, name, quantity, receiver, bonus, reward], i (date)}
        {let w = $derived(wanted[i])}
        {let details = $derived([
          team.length > 1 && w.need && `${kamas(quantity)} par personnage`,
          w.stock && w.missing && `${kamas(w.stock)} en stock, il en manque ${kamas(w.missing)}`,
        ].filter(Boolean).join(', '))}
        <li class={{ today: i === 0 }}>
          <span class="mut">{i === 0 ? "Aujourd'hui" : i === 1 ? 'Demain' : long(date)}, {receiver}</span>
          <div class="line"><span class="grow">{#if w.need}{kamas(w.need)} ×{' '}{/if}<CopyName {name} />{#if w.missing && costs[date]}<small><CostHint cost={costs[date]!} /></small>{/if}</span>
            {#if !w.need}<span class="tag">fait</span>{:else if !w.missing}<span class="tag">en stock</span>
            {:else}{#if costs[date]?.craft}<span class="tag">à crafter</span>{/if}{@render price(date, name)}{/if}</div>
          {#if details}<p class="mut">{details}</p>{/if}
          {#if i === 0 && names.length === 1 && team.length}
            <label><input type="checkbox" aria-label={`Offrande faite : ${team[0]}`} checked={done.has(team[0])} onchange={(e) => offer(team[0], e.currentTarget.checked)} /><span>Offrande faite</span></label>
          {:else if i === 0 && names.length}
            <div class="who"><span class="grow mut">{choosing ? "Qui fait l'Almanax ?" : `Offrande faite : ${done.size} sur ${team.length}`}</span>
              <button class="small-link" aria-expanded={choosing} onclick={() => (choosing = !choosing)}>{choosing ? 'Terminé' : 'Choisir les personnages'}</button></div>
            <div class="team" role="group" aria-label={choosing ? "Qui fait l'Almanax" : 'Offrande faite'}>
              {#if choosing}
                {#each names as n (n)}<label><input type="checkbox" aria-label={`Compter ${n}`} checked={!offered.away.includes(n)}
                    onchange={(e) => change({ almanaxFor: { character: n, on: e.currentTarget.checked } })} /><span>{n}</span></label>{/each}
              {:else}
                {#each team as n (n)}<label class={{ ok: done.has(n) }}><input type="checkbox" aria-label={`Offrande faite : ${n}`} checked={done.has(n)}
                    onchange={(e) => offer(n, e.currentTarget.checked)} /><span>{n}</span></label>{/each}
              {/if}
            </div>
          {/if}
          <span class="mut">{bonus}{#if i === 0 && reward}{' '}Récompense : {kamas(reward)} kamas{team.length > 1 ? ' par personnage' : ''}.{/if}</span>
          {#if editing === date && w.missing}<PriceEditor {id} saved={live.bump} />{/if}
        </li>
      {/each}
    </ul>
  {:else}<p class="warn">L'Almanax fourni avec cette version de ModuloFus s'arrête au {end}. Installe une version plus récente.</p>{/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  ul { list-style: none; margin: 0; padding: 0; }
  li { padding: 8px 0; border-bottom: 1px solid var(--line); }
  li:last-child { border: 0; }
  .line { display: flex; align-items: baseline; gap: 8px; margin: 2px 0; }
  small { font-weight: 400; }
  p.mut { margin: 0 0 2px; }
  .who { display: flex; gap: 8px; }
  .team { display: grid; grid-template-columns: 1fr 1fr; column-gap: 12px; margin-bottom: 4px; }
  label { display: flex; align-items: center; gap: 8px; min-height: 28px; cursor: pointer; }
  label span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ok { color: var(--mut); }
  .today .line { font-size: 17px; font-weight: 700; }
</style>
