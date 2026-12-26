<script lang="ts">
  import { type AppState, backend } from '../api'
  import type { Deals } from '../workshop'
  import { stale } from './coef'
  import { copy, toast } from './CopyName.svelte'
  import Facts from './Facts.svelte'
  import Few from './Few.svelte'
  import { ago, kamas, percent } from './format'
  import Frame from './Frame.svelte'
  import Icon from './Icon.svelte'
  import Line from './Line.svelte'
  import ListenHelp from './ListenHelp.svelte'
  import { changes } from './live.svelte'
  import { other } from './marks'
  import MovesList from './MovesList.svelte'
  import WatchList from './WatchList.svelte'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  let tab = $state<'deals' | 'splits'>('deals')
  let opened = $state<string | number | null>(null)
  let found = $state.raw<Deals | null>(null)
  $effect(() => {
    void live.count
    void backend.invoke<Deals>('market_deals').then((d) => (found = d))
  })
</script>

{#snippet copier(name: string)}<button class="x" aria-label={`Copier ${name}`} title="Copier le nom" onclick={() => copy(name)}><Icon name="copy" /></button>{/snippet}

<Frame title="Bonnes affaires" state={app} pinned={app.settings.panels.deals.pinned}
  help="Gain après taxe, face aux annonces de jets au moins équivalents. Les malus ne comptent pas. L'étoile d'une fiche fait suivre l'objet ici. Prix qui bougent : ce que tu as et ce que tu utilises, face au prix d'habitude du mois.">
  <WatchList visible={app.settings.panels.deals.visible} />
  <MovesList visible={app.settings.panels.deals.visible} />
  <div role="tablist" class="tabs">
    <button role="tab" aria-selected={tab === 'deals'} onclick={() => (tab = 'deals')}>Équipements</button>
    <button role="tab" aria-label="Lots à redécouper" title="Acheter un gros lot, revendre des petits" aria-selected={tab === 'splits'} onclick={() => (tab = 'splits')}>Lots</button>
  </div>
  {#if tab === 'deals'}
    <Few list={found?.deals ?? []} by={(_, i) => i}>
      {#snippet children(d, i)}
        <Line key={`d${i}`} bind:opened icon={d.item.icon} name={d.item.name} value={`+${kamas(d.gain)}`} good tag={stale(d.coef) && 'à vérifier'}
          line={`${kamas(d.price)} → ${kamas(d.worth)}${d.reason === 'jets' ? '' : ' brisé'}`}>
          {#snippet side()}{@render copier(d.item.name)}{/snippet}
          <Facts list={[
            ['Achète', kamas(d.price)],
            [d.reason === 'jets' ? 'Revends' : 'Brise pour', kamas(d.worth)],
            ['Jet', `${d.quality} %`],
            ['Détail', d.jets.slice(0, 4).join(', ')],
            ['Coefficient', d.coef && `${percent(d.coef.value)} ${ago(d.coef.at)}`, stale(d.coef)],
            ['Vu', ago(d.at)],
          ]} />
        </Line>
      {/snippet}
    </Few>
    {#if found?.deals.length}<p class="mut">Regarde les malus avant d'acheter</p>
    {:else if found?.watched}<p class="empty"><b>Rien à saisir sur {kamas(found.watched)} vus</b></p>
    {:else if found}<p class="empty"><b>Ouvre des équipements en HDV</b></p>{/if}
  {:else}
    <Few list={found?.splits ?? []} by={(s) => s.item.id}>
      {#snippet children(s)}
        <Line key={`s${s.item.id}`} bind:opened icon={s.item.icon} name={s.item.name} value={`+${kamas(s.gain)}`} good
          marks={[other(s.buy.shared || s.sell.shared)]} line={`Lot de ${kamas(s.buy.lot)} → lots de ${kamas(s.sell.lot)}`}>
          {#snippet side()}{@render copier(s.item.name)}{/snippet}
          <Facts list={[
            ['Achète', `1 lot de ${kamas(s.buy.lot)} à ${kamas(s.buy.price)}`],
            ['Revends', `${s.buy.lot / s.sell.lot} lots de ${s.sell.lot} à ${kamas(s.sell.price - 1)}`],
            ['Vu', `${ago(Math.min(s.buy.at, s.sell.at))}${s.buy.shared || s.sell.shared ? ', par un autre joueur' : ''}`],
          ]} />
        </Line>
      {/snippet}
    </Few>
    {#if found && !found.splits.length}<p class="empty"><b>Aucun lot à redécouper</b></p>{/if}
  {/if}
  {#if found && !found.watched && !(tab === 'deals' ? found.deals : found.splits).length}<ListenHelp state={app} />{/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  p { margin: 8px 0 0; }
</style>
