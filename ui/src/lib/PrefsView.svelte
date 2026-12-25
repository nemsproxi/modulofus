<script lang="ts">
  import { backend } from '../api'
  import type { JobView, Prefs } from '../workshop'
  import Switch from './Switch.svelte'

  let { prefs, saved }: { prefs: Prefs; saved: () => void } = $props()
  let jobs = $state.raw<[number, string][]>([])
  $effect(() => { void backend.invoke<JobView>('job_plan').then((j) => (jobs = j?.jobs ?? [])) })

  async function change(part: Partial<Prefs>) {
    await backend.invoke('craft_set_prefs', { prefs: { ...prefs, ...part } })
    saved()
  }
  /** Lit un nombre dans des bornes, sinon remet la valeur d'avant. */
  function number(input: HTMLInputElement, before: number, min: number, max: number, apply: (n: number) => void) {
    const n = Number(input.value.replace(',', '.'))
    if (!Number.isFinite(n) || n < min || n > max || input.value.trim() === '') { input.value = String(before); return }
    if (n !== before) apply(n)
  }
  function level(id: number, input: HTMLInputElement) {
    const before = prefs.jobLevels[id] ?? 0
    if (!input.value.trim()) input.value = '0'
    number(input, before, 0, 200, (n) => {
      const jobLevels: Record<string, number> = { ...prefs.jobLevels, [id]: Math.round(n) }
      if (!n) delete jobLevels[id]
      void change({ jobLevels })
    })
  }
  const enter = (e: KeyboardEvent) => e.key === 'Enter' && (e.currentTarget as HTMLElement).blur()
</script>

<label class="row"><span class="grow">Taxe de vente (%)</span>
  <input class="small" inputmode="decimal" aria-label="Taxe de vente (%)" value={String(prefs.tax / 100).replace('.', ',')} onkeydown={enter}
    onblur={(e) => number(e.currentTarget, prefs.tax / 100, 0, 100, (n) => change({ tax: Math.round(n * 100) }))} /></label>
<label class="row"><span class="grow">Signaler un prix après (h)</span>
  <input class="small" inputmode="numeric" aria-label="Signaler un prix après (h)" value={prefs.oldAfter} onkeydown={enter}
    onblur={(e) => number(e.currentTarget, prefs.oldAfter, 1, 8760, (n) => change({ oldAfter: Math.round(n) }))} /></label>
<div class="row"><span class="grow">Seulement mes métiers<br /><span class="mut">N'utilise que les sous-crafts que tu peux faire</span></span>
  <Switch label="Seulement mes métiers" on={prefs.onlyMyJobs} change={(onlyMyJobs) => change({ onlyMyJobs })} /></div>
{#if prefs.onlyMyJobs}
  <h3>Meilleur niveau, tous comptes confondus</h3>
  {#each jobs as [id, name] (id)}
    <label class="row"><span class="grow">{name}</span>
      <input class="small" inputmode="numeric" aria-label={`Niveau : ${name}`} placeholder="0" value={prefs.jobLevels[id] ?? ''} onkeydown={enter}
        onblur={(e) => level(id, e.currentTarget)} /></label>
  {/each}
{/if}
