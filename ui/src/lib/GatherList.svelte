<script lang="ts">
  import { backend } from '../api'
  import type { Stop } from '../workshop'
  import CopyName from './CopyName.svelte'
  import Few from './Few.svelte'
  import { kamas, plural } from './format'
  import ItemPic from './ItemPic.svelte'
  import Line from './Line.svelte'
  import { changes } from './live.svelte'

  /** Ingrédients déjà possédés par d'autres personnages, ou en banque : un passage par ligne. */
  let { next = false }: { /** Plus rien à acheter : c'est ce qui vient. */ next?: boolean } = $props()
  const live = changes()
  let stops = $state.raw<Stop[]>([])
  let who = $derived([...new Set(stops.map((s) => s.name || '?'))].join(', '))
  let opened = $state<string | number | null>(null)
  $effect(() => {
    void live.count
    void backend.invoke<Stop[]>('craft_gather').then((s) => (stops = s ?? []))
  })
  const key = (s: Stop) => `${s.name}${s.bank}`
  // Un ou deux passages : le premier est montré d'emblée, une seule fois.
  let shown = false
  $effect(() => { if (next && !shown && stops.length) { shown = true; if (stops.length < 3) opened = key(stops[0]) } })
</script>

{#if stops.length}
  <details name={next ? undefined : 'courses'} open={next}><summary>À rassembler <span class="mut cut">{who}</span></summary>
  <Few list={stops} by={key}>
    {#snippet children(s)}
      <Line key={key(s)} bind:opened icon={s.items[0].item.icon} name={s.name || '?'} line={s.bank ? 'En banque' : 'Dans son sac'} value={plural(s.items.length, 'objet')}>
        {#each s.items as { item, quantity } (item.id)}<div class="row"><ItemPic icon={item.icon} /><span class="grow">{kamas(quantity)} × <CopyName name={item.name} /></span></div>{/each}
      </Line>
    {/snippet}
  </Few>
  </details>
{/if}
