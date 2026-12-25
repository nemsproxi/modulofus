<script lang="ts">
  import { type AppState, backend } from '../api'
  import type { Deals } from '../workshop'
  import CopyName, { toast } from './CopyName.svelte'
  import { ago, kamas, plural } from './format'
  import Frame from './Frame.svelte'
  import { changes } from './live.svelte'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  let tab = $state<'deals' | 'splits'>('deals')
  let found = $state.raw<Deals | null>(null)
  $effect(() => {
    void live.count
    void backend.invoke<Deals>('market_deals').then((d) => (found = d))
  })
</script>

<Frame title="Bonnes affaires" state={app} pinned={app.settings.panels.deals.pinned}>
  <div role="tablist" class="tabs">
    <button role="tab" aria-selected={tab === 'deals'} onclick={() => (tab = 'deals')}>Équipements</button>
    <button role="tab" aria-selected={tab === 'splits'} onclick={() => (tab = 'splits')}>Lots à redécouper</button>
  </div>
  {#if tab === 'deals'}
    {#each found?.deals ?? [] as d, i (i)}
      <div class="row"><span class="grow text"><CopyName name={d.item.name} /> <span class="mut">jet à {d.quality} %</span><br />
          <span class="mut">{d.jets.slice(0, 4).join(', ')}</span><br />
          <span class="mut">{d.reason === 'jets' ? 'À revendre' : 'À briser'} : {kamas(d.worth)}, vu {ago(d.at)}</span></span>
        <span class="num right">{kamas(d.price)}<br /><span class="gain">+{kamas(d.gain)}</span></span></div>
    {:else}
      <p class="mut">{found?.watched ? `Rien à saisir dans ${plural(found.watched, 'équipement')} vu${found.watched > 1 ? 's' : ''} depuis 30 minutes.` : "Ouvre des équipements en HDV avec l'écoute réseau active : leurs annonces sont comparées toutes seules."}</p>
    {/each}
    {#if found?.deals.length}<p class="mut">Comparé aux annonces de jets au moins équivalents, après taxe. Les caractéristiques négatives ne comptent pas : regarde l'objet avant d'acheter.</p>{/if}
  {:else}
    {#each found?.splits ?? [] as s (s.item.id)}
      <div class="row"><span class="grow text"><CopyName name={s.item.name} /><br />
          <span class="mut">Achète 1 lot de {kamas(s.buy.lot)} à {kamas(s.buy.price)}</span><br />
          <span class="mut">Revends {s.buy.lot / s.sell.lot} lots de {s.sell.lot} à {kamas(s.sell.price - 1)}, vu {ago(Math.min(s.buy.at, s.sell.at))}</span></span>
        <span class="num gain">+{kamas(s.gain)}</span></div>
    {:else}<p class="mut">Aucun lot à redécouper dans les prix vus depuis 24 heures.</p>{/each}
  {/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  p { margin: 6px 0; }
  .text { padding: 4px 0; }
  .right { text-align: right; }
  .gain { color: var(--ac); font-weight: 650; }
</style>
