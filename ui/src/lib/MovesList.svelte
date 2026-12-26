<script lang="ts">
  import { untrack } from 'svelte'
  import { type AppState, backend } from '../api'
  import type { Move } from '../workshop'
  import { copy } from './CopyName.svelte'
  import Facts from './Facts.svelte'
  import Few from './Few.svelte'
  import { ago, kamas } from './format'
  import Icon from './Icon.svelte'
  import Line from './Line.svelte'
  import { changes } from './live.svelte'
  import { swing } from './swing'
  import { keeping } from './todo'

  /** `visible` : la fenêtre est affichée. Un signal montré ne revient pas les jours suivants. */
  let { state: app, visible, list = $bindable(null) }: { state: AppState; visible: boolean; list?: Move[] | null } = $props()
  const live = changes()
  let place = $state<HTMLElement>()
  $effect(() => {
    void live.count
    if (!place) return
    // Une fenêtre repliée garde sa page : rien n'y est sous les yeux du joueur.
    const shown = visible && (place.checkVisibility?.() ?? true)
    void untrack(() => keeping(app)).then((keep) => backend.invoke<Move[]>('price_moves', { ...keep, shown })).then((l) => (list = l ?? []))
  })
  let opened = $state<string | number | null>(null)
  const each = (m: Move, price: number) => (m.lot === 0 ? `≈ ${kamas(price)} l'unité` : m.lot === 1 ? kamas(price) : `${kamas(price)} les ${kamas(m.lot)}`)
</script>

<section bind:this={place}>
  {#if list?.length}
    <Few {list} by={(m) => m.item.id}>
      {#snippet children(m)}
        <Line key={m.item.id} bind:opened icon={m.item.icon} name={m.item.name} value={swing(m)} good line={`${m.up ? 'Vends' : 'Stocke'}, ${each(m, m.price)}`}>
          {#snippet side()}<button class="x" aria-label={`Copier ${m.item.name}`} title="Copier le nom" onclick={() => copy(m.item.name)}><Icon name="copy" /></button>{/snippet}
          <Facts list={[
            ["D'habitude", each(m, m.usual)],
            [m.up ? 'Tu en as' : 'Il en manque', kamas(m.count)],
            ['Vu', ago(m.at)],
            ['À vérifier', m.item.equipment && 'ses jets'],
          ]} />
        </Line>
      {/snippet}
    </Few>
  {:else if list}<p class="empty"><b>Rien n'a bougé</b></p>{/if}
</section>
