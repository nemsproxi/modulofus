<script lang="ts">
  import { backend, type AppState } from '../api'
  import type { JobGoal, JobView, Prefs } from '../workshop'
  import CopyName, { toast } from './CopyName.svelte'
  import { kamas, plural, signed } from './format'
  import Frame from './Frame.svelte'
  import { changes } from './live.svelte'
  import PriceEditor from './PriceEditor.svelte'
  import Switch from './Switch.svelte'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  let view = $state.raw<JobView | null>(null)
  let prefs = $state.raw<Prefs | null>(null)

  $effect(() => {
    void live.count
    void Promise.all([backend.invoke<JobView>('job_plan'), backend.invoke<Prefs>('craft_prefs')]).then(([v, p]) => { view = v; prefs = p })
  })
  async function change(part: Partial<JobGoal>) {
    await backend.invoke('craft_set_prefs', { prefs: { ...prefs!, job: { ...prefs!.job, ...part } } })
    live.bump()
  }
  function number(input: HTMLInputElement, before: number, max: number, apply: (n: number) => void) {
    const n = Number(input.value)
    if (!Number.isInteger(n) || n < 1 || n > max) { input.value = String(before); return }
    if (n !== before) apply(n)
  }
  const enter = (e: KeyboardEvent) => e.key === 'Enter' && (e.currentTarget as HTMLElement).blur()
  /** Tout ajouter à la liste de courses de Prix & craft. */
  async function shop() {
    const basket = { ...prefs!.basket }
    for (const s of view!.steps) basket[s.item.id] = (basket[s.item.id] ?? 0) + s.count
    await backend.invoke('craft_set_prefs', { prefs: { ...prefs!, basket } })
    added = true
  }
  let added = $state(false)
  let editing = $state<number | null>(null)
</script>

<Frame title="Métiers" state={app} pinned={app.settings.panels.jobs.pinned}>
  {#if view && prefs}
    {let goal = $derived(view.goal)}
    <label class="row"><span class="grow">Métier</span>
      <select aria-label="Métier" value={String(goal.job)} onchange={(e) => change({ job: Number(e.currentTarget.value) })}>
        {#each view.jobs as [id, name] (id)}<option value={String(id)}>{name}</option>{/each}
      </select></label>
    <div class="row"><span class="grow">Niveau</span>
      <input class="small" inputmode="numeric" aria-label="Niveau actuel" value={goal.from} onkeydown={enter} onblur={(e) => number(e.currentTarget, goal.from, 200, (from) => change({ from }))} />
      <span>à</span>
      <input class="small" inputmode="numeric" aria-label="Niveau visé" value={goal.to} onkeydown={enter} onblur={(e) => number(e.currentTarget, goal.to, 200, (to) => change({ to }))} /></div>
    <div class="row"><span class="grow">Compter la revente</span><Switch label="Compter la revente" on={goal.resale} change={(resale) => change({ resale })} /></div>
    <label class="row"><span class="grow">Exemplaires par objet, au plus</span>
      <input class="small" inputmode="numeric" aria-label="Exemplaires par objet" value={goal.cap} onkeydown={enter} onblur={(e) => number(e.currentTarget, goal.cap, 9999, (cap) => change({ cap }))} /></label>

    {#if goal.to <= goal.from}<p class="mut">Choisis un niveau visé plus haut que ton niveau actuel.</p>
    {:else}
      {#if view.steps.length}
        <h3>Plan (XP estimée)</h3>
        {#each view.steps as s, i (i)}
          <div class="row"><span class="grow"><span class="mut">{s.from} à {s.to} :</span> {kamas(s.count)} × <CopyName name={s.item.name} /></span></div>
        {/each}
        <div class="row" data-testid="job-total"><span class="grow">Coût des crafts</span><span class="num">{view.estimated ? '≈ ' : ''}{kamas(view.cost)}</span></div>
        {#if goal.resale}
          <div class="row"><span class="grow">Revente après taxe</span><span class="num">{kamas(view.resale)}</span></div>
          <p class="sum"><b>Bilan</b><b class="num">{signed(view.resale - view.cost)} kamas</b></p>
        {/if}
        {#if view.old}<p class="warn">Au moins un prix date de plus de {prefs.oldAfter} h</p>{/if}
        <button class="btn" onclick={shop} disabled={added}>{added ? 'Ajouté aux courses' : 'Ajouter aux courses'}</button>
      {/if}
      {#if view.reached < goal.to}<p class="warn">Le plan s’arrête au niveau {view.reached} : plus assez de recettes avec un prix connu.</p>{/if}
      {#if view.incomplete}
        <h3>{plural(view.incomplete, 'recette')} {view.incomplete > 1 ? 'écartées' : 'écartée'}, il manque des prix</h3>
        <p class="mut">À consulter d'abord en HDV :</p>
        {#each view.toCheck as { item, recipes } (item.id)}
          <div class="row"><span class="grow"><CopyName name={item.name} /></span><span class="mut">{plural(recipes, 'recette')}</span>
            <button class="price none" aria-label={`Prix de ${item.name}`} aria-expanded={editing === item.id} onclick={() => (editing = editing === item.id ? null : item.id)}>prix ?</button></div>
          {#if editing === item.id}<PriceEditor id={item.id} saved={live.bump} />{/if}
        {/each}
      {/if}
      <p class="mut">L'XP vient de l'ancienne formule du jeu : compare-la à un vrai craft avant d'acheter beaucoup.</p>
    {/if}
  {/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>
