<script lang="ts">
  import { onMount } from 'svelte'
  import { backend } from '../api'
  import type { AllCrafts } from '../workshop'
  import Field from './Field.svelte'
  import { kamas, parseCount, plural, signed } from './format'
  import { changes } from './live.svelte'

  let { open }: { open: (id: number) => void } = $props()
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

<div class="row">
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
  {#each all.rows as r (r.item.id)}
    <div class="row"><span class="grow text"><button class="link" onclick={() => open(r.item.id)}>{r.item.name}</button><br />
        <span class="mut">{r.job}, coût {kamas(r.cost)}</span></span>
      {#if r.suspicious}<span class="warn">à vérifier</span>{:else if r.old}<span class="mut">anciens</span>{/if}
      <span class={['num', { gain: r.profit > 0 }]}>{r.estimated ? '≈ ' : ''}{signed(r.profit)}<br /><span class="mut">{signed(Math.round(r.margin / 100))} %</span></span></div>
  {:else}<p class="mut">Aucune recette dont tu connais tous les prix.</p>{/each}
  {#if all.complete > all.rows.length}<p class="mut">Les {all.rows.length} meilleurs sur {kamas(all.complete)}</p>{/if}
  {#if all.incomplete}<p class="mut">{plural(all.incomplete, 'recette')} {all.incomplete > 1 ? 'écartées' : 'écartée'}, il manque des prix</p>{/if}
{/if}

<style>
  .level :global(input) { width: 46px; }
  .text { padding: 4px 0; }
  .num { text-align: right; }
  .gain { color: var(--ac); }
</style>
