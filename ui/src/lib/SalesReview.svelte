<script lang="ts">
  import { backend } from '../api'
  import type { SalesReview, ToReview } from '../workshop'
  import { copy } from './CopyName.svelte'
  import Facts from './Facts.svelte'
  import Few from './Few.svelte'
  import { ago, kamas, plural } from './format'
  import Line from './Line.svelte'
  import { changes } from './live.svelte'

  const live = changes()
  let review = $state.raw<SalesReview | null>(null)
  $effect(() => {
    void live.count
    void backend.invoke<SalesReview>('sales_review').then((r) => (review = r ?? null))
  })
  const size = (l: ToReview) => (l.lot === 1 ? (l.count > 1 ? `${l.count} à l'unité` : "à l'unité") : `${l.count > 1 ? `${l.count} lots` : 'lot'} de ${kamas(l.lot)}`)
  const back = (days: number) => (days < 0 ? 'Sans doute revenu' : days === 0 ? "Aujourd'hui" : `Dans ${plural(days, 'jour')}`)
  /** La raison la plus utile, en une ligne. */
  const why = (l: ToReview) => (l.rival ? `Moins cher${l.rival.shared ? ', vu par un autre' : ''} : ${kamas(l.rival.price)}` : l.slow ? `Invendu depuis ${l.slow} j` : back(l.endsIn ?? 0))
  let opened = $state<string | number | null>(null)
</script>

{#if review && (review.lines.length || review.unseen)}
  <h3>Ventes à revoir</h3>
  <Few list={review.lines} most={5} by={(l) => `${l.item.id}-${l.lot}-${l.price}`}>
    {#snippet children(l)}
      <Line key={`${l.item.id}-${l.lot}-${l.price}`} bind:opened icon={l.item.icon} name={l.item.name} count={l.lot > 1 ? `×${kamas(l.lot)}` : ''} line={why(l)} tag={l.tooLow ? 'anormal' : l.rival && l.item.equipment && 'jets ?'}>
        {#snippet side()}{#if l.put !== null}<button class="to num" title="Copier ce prix" aria-label={`Copier ${kamas(l.put)}, ${l.item.name}, ${size(l)}`} onclick={() => copy(String(l.put))}>{kamas(l.put)}</button>{/if}{/snippet}
        <Facts list={[
          ['En vente', `${size(l)} à ${kamas(l.price)}`],
          ['Par', l.sellers.join(' et ')],
          ['Moins cher', l.rival && `${kamas(l.rival.price)}, vu ${l.rival.shared ? 'par un autre joueur ' : ''}${ago(l.rival.at)}`],
          ['À vérifier', l.tooLow ? 'prix anormalement bas' : l.rival !== null && l.item.equipment && 'compare les jets', true],
          ['Invendu', l.slow !== null && `depuis ${plural(l.slow, 'jour')}`],
          ['Prix moyen', l.above !== null && `${kamas(l.above)} % au-dessus`],
          ['Retour', l.endsIn !== null && back(l.endsIn)],
        ]} />
        <div class="do"><button class="btn" onclick={() => copy(l.item.name)}>Copier le nom</button></div>
      </Line>
    {/snippet}
  </Few>
  {#if review.more || review.unseen}<p class="mut">{[review.more && plural(review.more, 'autre'), review.unseen && `${kamas(review.unseen)} à rouvrir en HDV`].filter(Boolean).join(', ')}</p>{/if}
{/if}

<style>
  p { margin: 6px 0; }
  .to { padding-right: 6px; color: var(--ac); font-size: 16px; font-weight: 600; text-decoration: underline dotted; text-underline-offset: 3px; }
</style>
