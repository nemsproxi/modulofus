<script lang="ts">
  import { onMount } from 'svelte'
  import { backend, type AppState } from '../api'
  import type { Item, JobGoal, JobView, Prefs } from '../workshop'
  import CopyName, { toast } from './CopyName.svelte'
  import Field from './Field.svelte'
  import Flags from './Flags.svelte'
  import { kamas, parseCount, parsePrice, plural, signed } from './format'
  import Frame from './Frame.svelte'
  import { changes } from './live.svelte'
  import PriceEditor from './PriceEditor.svelte'
  import Switch from './Switch.svelte'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  let jobs = $state.raw<[number, string][]>([])
  let view = $state.raw<JobView | null>(null)
  let oldAfter = $state(24)
  /** Reste affiché même quand son prix, une fois saisi, le fait sortir de la liste. */
  let editing = $state.raw<Item | null>(null)
  let added = $state('')
  let plan = $derived(JSON.stringify(view?.steps))

  onMount(() => { void backend.invoke<[number, string][]>('craft_jobs').then((j) => (jobs = j ?? [])) })
  $effect(() => {
    const turn = live.count
    void backend.invoke<JobView>('job_plan').then((v) => { if (turn === live.count) view = v })
    void backend.invoke<Prefs>('craft_prefs').then((p) => (oldAfter = p?.oldAfter ?? 24))
  })
  const change = (goal: Partial<JobGoal>) => void backend.invoke('craft_change', { change: { goal } }).then(live.bump)
  function number(text: string, max: number, apply: (n: number) => Partial<JobGoal>, min = 1) {
    const n = parseCount(text, min, max)
    if (n === null) return false
    change(apply(n))
  }
  function pack(text: string) {
    const price = parsePrice(text)
    if (price === undefined) return false
    change({ pack: price ?? 0 })
  }
  async function shop() {
    await backend.invoke('job_to_basket')
    added = plan
  }
</script>

<Frame title="Métiers" state={app} pinned={app.settings.panels.jobs.pinned}>
  {#if view}
    {let goal = $derived(view.goal)}
    <label class="row"><span class="grow">Métier</span>
      <select aria-label="Métier" value={String(goal.job)} onchange={(e) => change({ job: Number(e.currentTarget.value) })}>
        {#each jobs as [id, name] (id)}<option value={String(id)}>{name}</option>{/each}
      </select></label>
    <div class="row"><span class="grow">Niveau</span>
      <Field label="Niveau actuel" value={String(goal.from)} commit={(t) => number(t, 200, (from) => ({ from }))} />
      <span>à</span>
      <Field label="Niveau visé" value={String(goal.to)} commit={(t) => number(t, 200, (to) => ({ to }))} /></div>
    <div class="row"><span class="grow">Compter la revente</span><Switch label="Compter la revente" on={goal.resale} change={(resale) => change({ resale })} /></div>
    <div class="row"><span class="grow">Exemplaires par objet, au plus</span>
      <Field label="Exemplaires par objet" value={String(goal.cap)} commit={(t) => number(t, 999, (cap) => ({ cap }))} /></div>
    <div class="row"><span class="grow">Bonus d'XP (%)<br /><span class="mut">Almanax, événement</span></span>
      <Field label="Bonus d'XP (%)" value={String(goal.bonus)} commit={(t) => number(t, 500, (bonus) => ({ bonus }), 0)} /></div>
    <div class="row"><span class="grow">Prix d'un pack métier</span>
      <span class="wide"><Field label="Prix d'un pack métier" small={false} mode="decimal" placeholder="aucun" value={goal.pack ? kamas(goal.pack) : ''} commit={pack} /></span></div>

    {#if goal.to <= goal.from}<p class="mut">Choisis un niveau visé plus haut que ton niveau actuel.</p>
    {:else}
      {#if view.steps.length}
        <h3>Plan (XP estimée)</h3>
        {#each view.steps as s, i (i)}
          <div class="row"><span class="grow"><span class="mut">{s.from} à {s.to} :</span> {kamas(s.count)} × <CopyName name={s.item.name} /></span></div>
        {/each}
        <div class="row" data-testid="job-total"><span class="grow">Coût des crafts</span><span class="num">{view.estimated ? '≈ ' : ''}{kamas(view.cost)}</span></div>
        {#if goal.resale}
          <div class="row"><span class="grow">Revente après taxe</span><span class="num">{view.resaleEstimated ? '≈ ' : ''}{kamas(view.resale)}</span></div>
          <p class="sum"><b>Bilan</b><b class="num">{view.estimated || view.resaleEstimated ? '≈ ' : ''}{signed(view.resale - view.cost)} kamas</b></p>
        {/if}
        <Flags suspicious={view.suspicious} estimated={view.estimated || view.resaleEstimated} old={view.old} {oldAfter} />
        {#if goal.pack}
          {#if view.reached < goal.to}<p class="mut">Ton pack ne peut pas être comparé : le plan ne va pas jusqu'au bout.</p>
          {:else}
            {let own = $derived(view.cost - (goal.resale ? view.resale : 0))}
            <p class="pack"><b>{own <= goal.pack ? 'Faire soi-même' : 'Acheter le pack'} : {kamas(Math.abs(goal.pack - own))} kamas d'économie</b><br />
            <span class="mut">{goal.resale ? 'En comptant la revente de tes crafts' : 'Sans compter la revente de tes crafts'}</span></p>{/if}
        {/if}
        <button class="btn" onclick={shop} disabled={added === plan}>{added === plan ? 'Ajouté aux courses' : 'Ajouter aux courses'}</button>
      {/if}
      {#if view.reached < goal.to}<p class="warn">Le plan s’arrête au niveau {view.reached} : plus assez de recettes avec un prix connu.</p>{/if}
      {#if view.incomplete || editing}
        <h3>{plural(view.incomplete, 'recette')} {view.incomplete > 1 ? 'écartées' : 'écartée'}, il manque des prix</h3>
        <p class="mut">À consulter d'abord en HDV :</p>
        {#if editing}
          <div class="row"><b class="grow"><CopyName name={editing.name} /></b><button class="btn" onclick={() => (editing = null)}>Terminé</button></div>
          {#key editing.id}<PriceEditor id={editing.id} saved={live.bump} />{/key}
        {/if}
        {#each view.toCheck.filter((c) => c.item.id !== editing?.id) as { item, recipes } (item.id)}
          <div class="row"><span class="grow"><CopyName name={item.name} /></span><span class="mut">{plural(recipes, 'recette')}</span>
            <button class="price none" aria-label={`Prix de ${item.name}`} onclick={() => (editing = item)}>prix ?</button></div>
        {/each}
      {/if}
      <p class="mut">L'XP vient de l'ancienne formule du jeu : compare-la à un vrai craft avant d'acheter beaucoup. L'XP des sous-crafts n'est pas comptée.</p>
    {/if}
  {/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  .wide { width: 104px; flex: none; }
  .wide :global(input) { width: 100%; }
  .pack { margin: 6px 0; }
</style>
