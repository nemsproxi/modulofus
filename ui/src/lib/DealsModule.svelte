<script lang="ts">
  import { type AppState, backend } from '../api'
  import type { Deals, Move, Watched } from '../workshop'
  import { stale } from './coef'
  import { copy, toast } from './CopyName.svelte'
  import Facts from './Facts.svelte'
  import Few from './Few.svelte'
  import { ago, kamas, percent } from './format'
  import Frame from './Frame.svelte'
  import Icon from './Icon.svelte'
  import Line from './Line.svelte'
  import ListenHelp from './ListenHelp.svelte'
  import { changes, onTarget } from './live.svelte'
  import { other } from './marks'
  import MovesList from './MovesList.svelte'
  import WatchList from './WatchList.svelte'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  type Tab = 'watch' | 'moves' | 'deals' | 'splits'
  /** Une liste à la fois. Au départ, la première qui a quelque chose à montrer ; ensuite, elle ne change plus sous les yeux du joueur. */
  let tab = $state<Tab | null>(null)
  let watched = $state.raw<Watched | null>(null)
  let moves = $state.raw<Move[] | null>(null)
  let opened = $state<string | number | null>(null)
  let found = $state.raw<Deals | null>(null)
  let counts = $derived<Record<Tab, number>>({ watch: watched?.signals.length ?? 0, moves: moves?.length ?? 0, deals: found?.deals.length ?? 0, splits: found?.splits.length ?? 0 })
  const tabs: [id: Tab, name: string, about: string][] = [
    ['watch', 'Suivis', 'Objets suivis à bon prix'], ['moves', 'Ça bouge', 'Prix qui bougent : quoi vendre, quoi stocker'],
    ['deals', 'Équipements', 'Vendus moins que ce que valent leurs jets'], ['splits', 'Lots', 'Acheter un gros lot, revendre des petits'],
  ]
  /** Demandé par une autre fenêtre : une liste, ou l'objet à y trouver. */
  let wanted = $state('')
  onTarget((target) => (wanted = target))
  $effect(() => {
    if (tab === null && watched && moves && found) tab = tabs.find(([id]) => counts[id])?.[0] ?? 'deals'
    const place = tabs.find(([id]) => id === wanted)?.[0]
      ?? (watched?.signals.some((s) => String(s.item.id) === wanted) ? 'watch' : moves?.some((m) => String(m.item.id) === wanted) ? 'moves' : null)
    if (place) [tab, wanted] = [place, '']
  })
  function choose(id: Tab) { [tab, wanted] = [id, ''] }
  $effect(() => {
    void live.count
    void backend.invoke<Deals>('market_deals').then((d) => (found = d ?? { deals: [], splits: [], watched: 0 }))
  })
</script>

{#snippet copier(name: string)}<button class="x" aria-label={`Copier ${name}`} title="Copier le nom" onclick={() => copy(name)}><Icon name="copy" /></button>{/snippet}

<Frame title="Bonnes affaires" state={app} pinned={app.settings.panels.deals.pinned}
  help="Gain après taxe, face aux annonces de jets au moins équivalents, malus déduits. L'étoile d'une fiche fait suivre l'objet ici. Prix qui bougent : ce que tu as et ce que tu utilises, face au prix d'habitude du mois.">
  <div role="tablist" class="tabs">
    {#each tabs as [id, name, about] (id)}<button role="tab" title={about} aria-selected={tab === id} onclick={() => choose(id)}>{name}{#if counts[id]}&nbsp;<span class="mut">{counts[id]}</span>{/if}</button>{/each}
  </div>
  <!-- Toujours là : c'est leur nombre qui dit s'il y a quelque chose à voir. -->
  <div hidden={tab !== 'watch'}><WatchList visible={app.settings.panels.deals.visible && tab === 'watch'} bind:watched /></div>
  <div hidden={tab !== 'moves'}><MovesList state={app} visible={app.settings.panels.deals.visible && tab === 'moves'} bind:list={moves} /></div>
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
  {:else if tab === 'splits'}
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
  {#if found && !found.watched && (tab === 'deals' || tab === 'splits') && !counts[tab]}<ListenHelp state={app} />{/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>
