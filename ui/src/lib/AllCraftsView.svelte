<script lang="ts">
  import { onMount } from 'svelte'
  import { type AppState, backend } from '../api'
  import type { AllCrafts } from '../workshop'
  import Field from './Field.svelte'
  import { kamas, parseCount, plural, signed } from './format'
  import Few from './Few.svelte'
  import Line from './Line.svelte'
  import ListenHelp from './ListenHelp.svelte'
  import { changes } from './live.svelte'
  import { old } from './marks'

  let { state: app, open }: { state: AppState; open: (id: number) => void } = $props()
  const live = changes()
  let jobs = $state.raw<[number, string][]>([])
  let filter = $state.raw<{ job: number | null; min: number; max: number }>({ job: null, min: 1, max: 200 })
  let all = $state.raw<AllCrafts | null>(null)
  onMount(() => { void backend.invoke<[number, string][]>('craft_jobs').then((j) => (jobs = j ?? [])) })
  $effect(() => {
    void live.count
    const wanted = filter
    void backend.invoke<AllCrafts>('craft_all', { filter: wanted }).then((r) => { if (wanted === filter) all = r })
  })
  function level(text: string, name: 'min' | 'max') {
    const n = parseCount(text, 1, 200)
    if (n === null) return false
    filter = { ...filter, [name]: n }
  }
</script>

<div class="filter">
  <select class="grow" aria-label="Métier" value={String(filter.job ?? '')} onchange={(e) => (filter = { ...filter, job: Number(e.currentTarget.value) || null })}>
    <option value="">Tous les métiers</option>
    {#each jobs as [id, name] (id)}<option value={String(id)}>{name}</option>{/each}
  </select>
  <span class="mut">niv.</span>
  <span class="level"><Field label="Niveau minimum" value={String(filter.min)} commit={(t) => level(t, 'min')} /></span>
  <span class="mut">à</span>
  <span class="level"><Field label="Niveau maximum" value={String(filter.max)} commit={(t) => level(t, 'max')} /></span>
</div>
{#if all}
  <Few list={all.rows} most={8} by={(r) => r.item.id}>
    {#snippet children(r)}
      <Line icon={r.item.icon} name={r.item.name} run={() => open(r.item.id)} value={`${r.estimated ? '≈ ' : ''}${signed(r.profit)}`} good={r.profit > 0}
        tag={r.suspicious && 'à vérifier'} marks={[old(r.old)]} line={`Coût ${kamas(r.cost)}, ${signed(Math.round(r.margin / 100))} %`} />
    {/snippet}
  </Few>
  {#if !all.rows.length}<p class="empty"><b>Pas encore assez de prix</b></p>{/if}
  {#if !all.rows.length}<ListenHelp state={app} />{/if}
  {#if all.incomplete}<p class="mut">{plural(all.incomplete, 'recette')} sans tous les prix</p>{/if}
{/if}

<style>
  .filter { display: flex; align-items: center; gap: 6px; margin: 6px 0; }
  .level :global(input) { width: 46px; }
</style>
