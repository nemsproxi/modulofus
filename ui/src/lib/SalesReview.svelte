<script lang="ts">
  import { backend } from '../api'
  import type { SalesReview, ToReview } from '../workshop'
  import CopyName, { copy } from './CopyName.svelte'
  import { ago, kamas, plural } from './format'
  import ItemPic from './ItemPic.svelte'
  import { changes } from './live.svelte'

  const live = changes()
  let review = $state.raw<SalesReview | null>(null)
  $effect(() => {
    void live.count
    void backend.invoke<SalesReview>('sales_review').then((r) => (review = r ?? null))
  })
  const size = (l: ToReview) => (l.lot === 1 ? (l.count > 1 ? `${l.count} à l'unité` : "à l'unité") : `${l.count > 1 ? `${l.count} lots` : 'lot'} de ${kamas(l.lot)}`)
  const back = (days: number) => (days < 0 ? 'Les 28 jours sont passés : sans doute revenu' : days === 0 ? "Revient aujourd'hui" : `Revient dans ${plural(days, 'jour')}`)
  function why(l: ToReview): string[] {
    const list: string[] = []
    if (l.rival) list.push(`Moins cher : ${kamas(l.rival.price)}, vu ${l.rival.shared ? 'par un autre joueur ' : ''}${ago(l.rival.at)}${l.item.equipment ? ', compare les jets' : l.tooLow ? ', anormalement bas' : ''}`)
    if (l.slow) list.push(`Pas vendu depuis ${plural(l.slow, 'jour')}${l.above ? `, ${kamas(l.above)} % au-dessus du prix moyen` : ''}`)
    if (l.endsIn !== null) list.push(back(l.endsIn))
    return list
  }
</script>

{#if review && (review.lines.length || review.unseen)}
  <h3>Ventes à revoir</h3>
  {#each review.lines as l (`${l.item.id}-${l.lot}-${l.price}`)}
    <div class="row"><ItemPic icon={l.item.icon} size={28} /><span class="grow text"><CopyName name={l.item.name} /><br />
        <span class="mut">{size(l)}, à {kamas(l.price)}{l.sellers.length ? `, par ${l.sellers.join(' et ')}` : ''}</span>{#each why(l) as reason (reason)}<br /><span>{reason}</span>{/each}</span>
      {#if l.put !== null}<button class="to num" title="Copier ce prix" aria-label={`Copier ${kamas(l.put)}, ${l.item.name}, ${size(l)}`} onclick={() => copy(String(l.put))}>{kamas(l.put)}</button>{/if}</div>
  {/each}
  {#if review.more}<p class="mut">Et {plural(review.more, 'autre')}, moins {review.more > 1 ? 'chers' : 'cher'}.</p>{/if}
  {#if review.lines.some((l) => l.put !== null)}<p class="mut">À droite, le prix à mettre. Changer un prix coûte la taxe de mise en vente.</p>{/if}
  {#if review.unseen}<p class="mut">{plural(review.unseen, 'objet')} en vente sans prix récent : ouvre-{review.unseen > 1 ? 'les' : 'le'} en HDV pour savoir où tu en es.</p>{/if}
{/if}

<style>
  p { margin: 6px 0; }
  .text { padding: 5px 0; font-size: 13px; }
  .text :global(.copy) { font-size: 14px; }
  .to { color: var(--ac); font-size: 16px; font-weight: 600; text-decoration: underline dotted; text-underline-offset: 3px; }
</style>
