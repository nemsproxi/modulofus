<script lang="ts">
  import { backend } from '../api'
  import type { Move } from '../workshop'
  import { copy } from './CopyName.svelte'
  import Facts from './Facts.svelte'
  import { ago, kamas } from './format'
  import Icon from './Icon.svelte'
  import { readKept } from './kept'
  import Line from './Line.svelte'
  import { changes } from './live.svelte'
  import { swing } from './swing'

  /** `visible` : la fenêtre est affichée. Un signal montré ne revient pas les jours suivants. */
  let { visible }: { visible: boolean } = $props()
  const live = changes()
  let place = $state<HTMLElement>()
  let list = $state.raw<Move[]>([])
  $effect(() => {
    void live.count
    if (!place) return
    // Une fenêtre repliée garde sa page : rien n'y est sous les yeux du joueur.
    const shown = visible && (place.checkVisibility?.() ?? true)
    void backend.invoke<Move[]>('price_moves', { kept: readKept(), shown }).then((l) => (list = l ?? []))
  })
  let opened = $state<string | number | null>(null)
  const each = (m: Move, price: number) => (m.lot === 0 ? `≈ ${kamas(price)} l'unité` : m.lot === 1 ? kamas(price) : `${kamas(price)} les ${kamas(m.lot)}`)
</script>

<section bind:this={place}>
  {#if list.length}
    <h3>Prix qui bougent</h3>
    {#each list as m (m.item.id)}
      <Line key={m.item.id} bind:opened icon={m.item.icon} name={m.item.name} value={swing(m)} good line={`${m.up ? 'Vends' : 'Stocke'}, ${each(m, m.price)}`}>
        {#snippet side()}<button class="x" aria-label={`Copier ${m.item.name}`} title="Copier le nom" onclick={() => copy(m.item.name)}><Icon name="copy" /></button>{/snippet}
        <Facts list={[
          ["D'habitude", each(m, m.usual)],
          [m.up ? 'Tu en as' : 'Il en manque', kamas(m.count)],
          ['Vu', ago(m.at)],
          ['À vérifier', m.item.equipment && 'ses jets'],
        ]} />
      </Line>
    {/each}
  {/if}
</section>

<style>
  section:has(*) { margin-bottom: 10px; }
</style>
