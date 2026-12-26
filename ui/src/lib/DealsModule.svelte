<script lang="ts">
  import { type AppState, backend } from '../api'
  import type { Deals } from '../workshop'
  import { coefOf } from './coef'
  import CopyName, { toast } from './CopyName.svelte'
  import { ago, kamas, plural } from './format'
  import Frame from './Frame.svelte'
  import ItemPic from './ItemPic.svelte'
  import ListenHelp from './ListenHelp.svelte'
  import { changes } from './live.svelte'
  import WatchList from './WatchList.svelte'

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
  <WatchList visible={app.settings.panels.deals.visible} />
  <div role="tablist" class="tabs">
    <button role="tab" aria-selected={tab === 'deals'} onclick={() => (tab = 'deals')}>Équipements</button>
    <button role="tab" aria-selected={tab === 'splits'} onclick={() => (tab = 'splits')}>Lots à redécouper</button>
  </div>
  <div class="list">
    {#if tab === 'deals'}
      {#each found?.deals ?? [] as d, i (i)}
        <div class="deal">
          <ItemPic icon={d.item.icon} size={28} /><span><CopyName name={d.item.name} /> <span class="mut">jet à {d.quality} %</span></span><b class="num gain">+{kamas(d.gain)}</b>
          <span class="how">Achète à <b class="num">{kamas(d.price)}</b>, {d.reason === 'jets' ? 'revends' : 'brise pour'} <b class="num">{kamas(d.worth)}</b></span>
          <span class="mut how">{d.jets.slice(0, 4).join(', ')}{d.coef ? `, ${coefOf(d.coef)}` : ''}. Vu {ago(d.at)}</span>
        </div>
      {:else}
        <p class="empty">{#if found?.watched}{`Rien à saisir dans ${plural(found.watched, 'équipement')} vu${found.watched > 1 ? 's' : ''} depuis 30 minutes.`}{:else}<b>Ouvre des équipements en HDV</b>Avec l'écoute réseau active, leurs annonces sont comparées toutes seules.{/if}</p>
      {/each}
    {:else}
      {#each found?.splits ?? [] as s (s.item.id)}
        <div class="deal">
          <ItemPic icon={s.item.icon} size={28} /><span><CopyName name={s.item.name} /></span><b class="num gain">+{kamas(s.gain)}</b>
          <span class="how">Achète 1 lot de {kamas(s.buy.lot)} à <b class="num">{kamas(s.buy.price)}</b></span>
          <span class="how">Revends {s.buy.lot / s.sell.lot} lots de {s.sell.lot} à <b class="num">{kamas(s.sell.price - 1)}</b></span>
          <span class="mut how">Vu {ago(Math.min(s.buy.at, s.sell.at))}</span>
        </div>
      {:else}<p class="empty"><b>Aucun lot à redécouper</b>Les prix vus depuis 24 heures sont comparés. Ouvre des ressources en HDV pour en ajouter.</p>{/each}
    {/if}
  </div>
  {#if found && !found.watched && !(tab === 'deals' ? found.deals : found.splits).length}<ListenHelp state={app} />{/if}
  {#if tab === 'deals' && found?.deals.length}<p class="mut">Après taxe, face aux annonces de jets au moins équivalents. Les malus ne comptent pas : regarde l'objet avant d'acheter.</p>{/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  p { margin: 8px 0 0; }
  .deal { display: grid; grid-template-columns: 28px 1fr auto; gap: 2px 8px; padding: 9px 0; border-bottom: 1px solid var(--line); }
  .deal:first-child { padding-top: 2px; }
  .how { grid-column: 2 / -1; }
  .deal > :global(.pic) { grid-row: 1 / span 3; margin-top: 2px; }
  .how b { font-weight: 600; }
  .gain { color: var(--ac); font-size: 17px; font-weight: 600; }
</style>
