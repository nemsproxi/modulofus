<script lang="ts">
  import { onMount } from 'svelte'
  import { type AppState, backend } from '../api'
  import type { AllCrafts } from '../workshop'
  import Field from './Field.svelte'
  import { kamas, parseCount, plural, signed } from './format'
  import ItemPic from './ItemPic.svelte'
  import ListenHelp from './ListenHelp.svelte'
  import { changes } from './live.svelte'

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
  <div class="list">
    {#each all.rows as r (r.item.id)}
      <button class="row go" aria-label={r.item.name} onclick={() => open(r.item.id)}><ItemPic icon={r.item.icon} size={28} /><span class="grow text">{r.item.name}<br />
          <span class="mut">{r.job}, coût {kamas(r.cost)}{#if r.suspicious}, <span class="warn">à vérifier</span>{:else if r.old}, prix anciens{/if}</span></span>
        <span class="num"><b class={{ gain: r.profit > 0 }}>{r.estimated ? '≈ ' : ''}{signed(r.profit)}</b><br /><span class="mut">{signed(Math.round(r.margin / 100))} %</span></span></button>
    {:else}<p class="empty"><b>Aucune recette dont tu connais tous les prix</b>Fais défiler l'HDV avec l'écoute réseau active : les prix s'ajoutent tout seuls.</p>{/each}
  </div>
  {#if !all.rows.length}<ListenHelp state={app} />{/if}
  {#if all.complete > all.rows.length}<p class="mut">Les {all.rows.length} meilleurs sur {kamas(all.complete)}</p>{/if}
  {#if all.incomplete}<p class="mut">{plural(all.incomplete, 'recette')} {all.incomplete > 1 ? 'écartées' : 'écartée'}, il manque des prix</p>{/if}
{/if}

<style>
  .filter { display: flex; align-items: center; gap: 6px; margin: 6px 0; }
  .level :global(input) { width: 46px; }
  .text { padding: 4px 0; }
  .row { line-height: 1.3; }
  .num { text-align: right; }
  .num b { font-size: 16px; font-weight: 600; }
  .warn { padding: 0; }
  .gain { color: var(--ac); }
</style>
