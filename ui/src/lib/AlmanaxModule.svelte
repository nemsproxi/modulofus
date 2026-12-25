<script lang="ts">
  import { backend, type AppState } from '../api'
  import data from '../data/almanax.json'
  import type { Cost } from '../workshop'
  import CopyName, { toast } from './CopyName.svelte'
  import CostHint from './CostHint.svelte'
  import { day } from './desk'
  import { kamas } from './format'
  import Frame from './Frame.svelte'
  import { changes } from './live.svelte'
  import PriceEditor from './PriceEditor.svelte'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  const DAYS = 7
  const all = data.days as [string, number, string, number, string, string, number][]
  let costs = $state.raw<(Cost | null)[]>([])
  let editing = $state<string | null>(null)
  // `live.count` avance chaque minute : la page change toute seule à minuit.
  let today = $derived((live.count, day(new Date())))
  let start = $derived(all.findIndex((d) => d[0] === today))
  let shown = $derived(start < 0 ? [] : all.slice(start, start + DAYS))
  const long = (iso: string) => {
    const [y, m, d] = iso.split('-').map(Number)
    return new Date(y, m - 1, d).toLocaleDateString('fr-FR', { weekday: 'long', day: 'numeric', month: 'long' })
  }
  const end = new Date(`${all.at(-1)![0]}T12:00:00`).toLocaleDateString('fr-FR', { day: 'numeric', month: 'long', year: 'numeric' })

  $effect(() => {
    void live.count
    const items = shown.map((d) => [d[1], d[3]])
    if (items.length) void backend.invoke<(Cost | null)[]>('craft_costs', { items }).then((c) => (costs = c ?? []))
  })
</script>

{#snippet price(i: number)}
  {let c = $derived(costs[i])}
  <button class={['price', { none: !c || c.missing > 0, old: c?.old || c?.suspicious }]} aria-label={`Prix de ${shown[i][2]}`}
    onclick={() => (editing = editing === shown[i][0] ? null : shown[i][0])}>{c && !c.missing ? `${c.estimated ? '≈ ' : ''}${kamas(c.total)}` : 'prix ?'}</button>
{/snippet}

<Frame title="Almanax" state={app} pinned={app.settings.panels.almanax.pinned}>
  {#if shown.length}
    <ul>
      {#each shown as [date, id, name, quantity, receiver, bonus, reward], i (date)}
        <li class={{ today: i === 0 }}>
          <span class="mut">{i === 0 ? "Aujourd'hui" : i === 1 ? 'Demain' : long(date)}, {receiver}</span>
          <div class="line"><span class="grow">{kamas(quantity)} × <CopyName {name} />{#if costs[i]}<small><CostHint cost={costs[i]!} /></small>{/if}</span>
            {#if costs[i]?.craft}<span class="tag">à crafter</span>{/if}{@render price(i)}</div>
          <span class="mut">{bonus}{#if i === 0 && reward}{' '}Récompense : {kamas(reward)} kamas.{/if}</span>
          {#if editing === date}<PriceEditor {id} saved={live.bump} />{/if}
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
  .line { display: flex; gap: 8px; margin: 2px 0; }
  small { font-weight: 400; }
  .line .tag { align-self: center; }
  .today .line { font-size: 17px; font-weight: 700; }
</style>
