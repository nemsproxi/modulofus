<script lang="ts">
  import { backend } from '../api'
  import type { Signal, Watched } from '../workshop'
  import CopyName from './CopyName.svelte'
  import { ago, kamas, plural } from './format'
  import ItemPic from './ItemPic.svelte'
  import { changes } from './live.svelte'

  /** `visible` : la fenêtre est affichée. Une offre montrée ne compte plus sur la barre. */
  let { visible }: { visible: boolean } = $props()
  const live = changes()
  let place = $state<HTMLElement>()
  let watched = $state.raw<Watched | null>(null)
  $effect(() => {
    void live.count
    if (!place) return
    // Une fenêtre repliée garde sa page : rien n'y est sous les yeux du joueur.
    const shown = visible && (place.checkVisibility?.() ?? true)
    void backend.invoke<Watched>('watch_list', { shown }).then((w) => (watched = w ?? null))
  })
  const size = (s: Signal) => (s.lot === 1 ? "À l'unité" : `Lot de ${kamas(s.lot)}`)
</script>

<section bind:this={place}>
  {#if watched?.signals.length}
    <h3>Tes objets suivis, à saisir</h3>
    {#each watched.signals as s (s.item.id)}
      <div class="signal">
        <ItemPic icon={s.item.icon} size={28} /><CopyName name={s.item.name} />{#if s.usual && s.usual > s.price}<b class="num gain">−{Math.round(100 - (s.price * 100) / s.usual)} %</b>{:else}<b></b>{/if}
        <span class="how">{size(s)} à <b class="num">{kamas(s.price)}</b>{#if s.usual}, d'habitude {kamas(s.usual)}{/if}{#if s.goal}, ton prix {kamas(s.goal)}{/if}</span>
        <span class="mut how">{s.shared ? `Vu par un autre joueur ${ago(s.at)} : va voir` : `Vu ${ago(s.at)}`}{s.item.equipment ? ', regarde ses jets' : ''}</span>
      </div>
    {/each}
  {:else if watched}
    <p class="mut">{watched.followed ? `${plural(watched.followed, 'objet suivi', 'objets suivis')} : rien sous le prix habituel.` : "Mets l'étoile sur la fiche d'un objet : il apparaît ici quand il est vu nettement sous son prix habituel."}</p>
  {/if}
</section>

<style>
  section { margin-bottom: 10px; }
  h3 { margin-top: 0; }
  p { margin: 0; }
  .signal { display: grid; grid-template-columns: 28px 1fr auto; gap: 1px 8px; padding: 6px 0; border-bottom: 1px solid var(--line); }
  .signal > :global(.pic) { grid-row: 1 / span 3; margin-top: 3px; }
  .how { grid-column: 2 / -1; }
  .how b { font-weight: 600; }
  .gain { color: var(--ac); font-weight: 600; }
</style>
