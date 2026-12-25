<script lang="ts">
  import { onMount } from 'svelte'
  import { backend } from '../api'
  import type { Change, Prefs } from '../workshop'
  import Field from './Field.svelte'
  import { parseCount } from './format'
  import Switch from './Switch.svelte'

  let { prefs, saved }: { prefs: Prefs; saved: () => void } = $props()
  let jobs = $state.raw<[number, string][]>([])
  onMount(() => { void backend.invoke<[number, string][]>('craft_jobs').then((j) => (jobs = j ?? [])) })

  const change = (change: Change) => void backend.invoke('craft_change', { change }).then(saved)
  function tax(text: string) {
    const n = Number(text.replace(',', '.'))
    if (!text.trim() || !Number.isFinite(n) || n < 0 || n > 100) return false
    change({ tax: Math.round(n * 100) })
  }
  function hours(text: string) {
    const oldAfter = parseCount(text, 1, 8760)
    if (oldAfter === null) return false
    change({ oldAfter })
  }
  function level(job: number, text: string) {
    const n = parseCount(text, 0, 200)
    if (n === null) return false
    change({ jobLevel: { job, level: n } })
  }
</script>

<div class="row"><span class="grow">Taxe de vente (%)</span>
  <Field label="Taxe de vente (%)" mode="decimal" value={String(prefs.tax / 100).replace('.', ',')} commit={tax} /></div>
<div class="row"><span class="grow">Signaler un prix après (h)</span>
  <Field label="Signaler un prix après (h)" value={String(prefs.oldAfter)} commit={hours} /></div>
<div class="row"><span class="grow">Seulement mes métiers<br /><span class="mut">N'utilise que les sous-crafts que tu peux faire</span></span>
  <Switch label="Seulement mes métiers" on={prefs.onlyMyJobs} change={(onlyMyJobs) => change({ onlyMyJobs })} /></div>
{#if prefs.onlyMyJobs}
  <h3>Meilleur niveau, tous comptes confondus</h3>
  {#each jobs as [id, name] (id)}
    <div class="row"><span class="grow">{name}</span>
      <Field label={`Niveau : ${name}`} value={String(prefs.jobLevels[id] ?? '')} commit={(text) => level(id, text)} /></div>
  {/each}
{/if}
