<script lang="ts">
  import { backend } from '../api'
  import type { Signal, Watched } from '../workshop'
  import { copy } from './CopyName.svelte'
  import Facts from './Facts.svelte'
  import Few from './Few.svelte'
  import { ago, kamas, plural } from './format'
  import Icon from './Icon.svelte'
  import Line from './Line.svelte'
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
  let opened = $state<string | number | null>(null)
  /** Une offre d'un autre joueur est peut-être partie, et un équipement pas cher a souvent de mauvais jets. */
  const doubt = (s: Signal) => (s.shared ? ', vu par un autre' : s.item.equipment ? ', regarde ses jets' : '')
</script>

<section bind:this={place}>
  {#if watched?.signals.length}
    <h3>Objets suivis</h3>
    <Few list={watched.signals} most={4} by={(s) => s.item.id}>
      {#snippet children(s)}
        <Line key={s.item.id} bind:opened icon={s.item.icon} name={s.item.name} value={s.usual && s.usual > s.price ? `−${Math.round(100 - (s.price * 100) / s.usual)} %` : ''} good
          count={s.lot > 1 ? `×${kamas(s.lot)}` : ''} line={`${kamas(s.price)}${doubt(s)}`}>
          {#snippet side()}<button class="x" aria-label={`Copier ${s.item.name}`} title="Copier le nom" onclick={() => copy(s.item.name)}><Icon name="copy" /></button>{/snippet}
          <Facts list={[
            ["D'habitude", s.usual !== null && kamas(s.usual)],
            ['Ton prix', s.goal !== null && kamas(s.goal)],
            ['Vu', `${ago(s.at)}${s.shared ? ', par un autre joueur' : ''}`],
            ['À vérifier', s.item.equipment && 'ses jets'],
          ]} />
        </Line>
      {/snippet}
    </Few>
  {:else if watched?.followed}<p class="mut">{plural(watched.followed, 'suivi')}, rien à saisir</p>{/if}
</section>

<style>
  section:has(*) { margin-bottom: 10px; }
  h3 { margin-top: 0; }
  p { margin: 0; }
</style>
