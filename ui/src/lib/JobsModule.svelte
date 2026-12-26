<script lang="ts">
  import { onMount } from 'svelte'
  import { backend, type AppState } from '../api'
  import { almanaxDay } from './almanax'
  import type { Item, JobGoal, JobView, Prefs } from '../workshop'
  import CopyName, { toast } from './CopyName.svelte'
  import Field from './Field.svelte'
  import Flags from './Flags.svelte'
  import { kamas, parseCount, parsePrice, plural, signed } from './format'
  import Frame from './Frame.svelte'
  import Icon from './Icon.svelte'
  import ItemPic from './ItemPic.svelte'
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
  let whole = $state(false)
  let missing = $state(false)
  let plan = $derived(JSON.stringify(view?.steps))

  onMount(() => { void backend.invoke<[number, string][]>('craft_jobs').then((j) => (jobs = j ?? [])) })
  $effect(() => {
    const turn = live.count
    void backend.invoke<JobView>('job_plan', { today: almanaxDay(new Date()) }).then((v) => { if (turn === live.count) view = v })
    void backend.invoke<Prefs>('craft_prefs').then((p) => (oldAfter = p?.oldAfter ?? 24))
  })
  /** Attendre un bonus proche peut valoir le coup. */
  function gift({ kind, percent, day, ahead }: NonNullable<JobView['perk']>): string {
    const when = ahead === 0 ? "Aujourd'hui" : ahead === 1 ? 'Demain' : new Date(`${day}T12:00:00`).toLocaleDateString('fr-FR', { weekday: 'long', day: 'numeric', month: 'long' })
    return `${when.charAt(0).toUpperCase()}${when.slice(1)} : ${{ xp: `+${percent} % d'XP`, saves: `${percent} % d'ingrédients économisés`, more: `+${percent} % d'objets` }[kind]}`
  }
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
  /** Les noms sont copiés l'un après l'autre : la tournée se suit dans Prix & craft. */
  async function check() {
    await backend.invoke('round_check', { items: view!.toCheck.map((c) => c.item.id) })
    await backend.invoke('open_on', { id: 'craft', target: 'review' })
  }
  async function shop() {
    await backend.invoke('job_to_basket', { today: almanaxDay(new Date()) })
    added = plan
  }
</script>

<Frame title="Métiers" state={app} pinned={app.settings.panels.jobs.pinned}
  help="Chaque métier garde ses niveaux. L'XP de l'Almanax du jour est déjà comptée, celle d'un événement s'ajoute dans Réglages. L'XP vient de l'ancienne formule du jeu, sans les sous-crafts. Compare-la à un vrai craft avant d'acheter beaucoup.">
  {#if view}
    {let goal = $derived(view.goal)}
    <div class="fields goal">
      <label>Métier<select aria-label="Métier" value={String(goal.job)} onchange={(e) => change({ job: Number(e.currentTarget.value) })}>
        {#each jobs as [id, name] (id)}<option value={String(id)}>{name}</option>{/each}
      </select></label>
      <label>Niveau<Field label="Niveau actuel" value={String(goal.from)} commit={(t) => number(t, 200, (from) => ({ from }))} /></label>
      <label>Au<Field label="Niveau visé" value={String(goal.to)} commit={(t) => number(t, 200, (to) => ({ to }))} /></label>
    </div>

    {#if view.perk}<p class={['perk', { now: !view.perk.ahead }]} title="Almanax"><Icon name="almanax" />{gift(view.perk)}</p>{/if}
    {#if goal.to <= goal.from}<p class="empty"><b>Vise un niveau plus haut</b></p>
    {:else}
      {#if view.steps.length}
        <div class="tiles">
          <div data-testid="job-total"><span>Coût</span><b>{view.estimated ? '≈ ' : ''}{kamas(view.cost)}</b></div>
          {#if goal.resale}<div><span>Revente</span><b>{view.resaleEstimated ? '≈ ' : ''}{kamas(view.resale)}</b></div>{/if}
        </div>
        {#if goal.resale}<p class="grand">Bilan{#key view.resale - view.cost}<b class="num bump">{view.estimated || view.resaleEstimated ? '≈ ' : ''}{signed(view.resale - view.cost)} kamas</b>{/key}</p>{/if}
        <Flags suspicious={view.suspicious} estimated={view.estimated || view.resaleEstimated} old={view.old} {oldAfter} />
        {#if goal.pack}
          {#if view.reached < goal.to}<p class="mut">Pack pas comparable : plan incomplet</p>
          {:else}
            {let own = $derived(view.cost - (goal.resale ? view.resale : 0))}
            <p class="pack"><b>{own <= goal.pack ? 'Faire soi-même' : 'Acheter le pack'} : {kamas(Math.abs(goal.pack - own))} kamas d'économie</b></p>{/if}
        {/if}
        <h3>Plan (XP estimée)</h3>
        <div class="list">
          {#each view.steps as s, i (i)}
            <div class="row"><ItemPic icon={s.item.icon} /><span class="grow">{kamas(s.count)} × <CopyName name={s.item.name} /></span><span class="mut num">{s.from} à {s.to}</span></div>
          {/each}
        </div>
        <button class="btn wide" onclick={shop} disabled={added === plan}>{added === plan ? 'Ajouté aux courses' : 'Ajouter aux courses'}</button>
      {/if}
      {#if view.reached < goal.to}<p class="warn">Arrêt au niveau {view.reached} : prix manquants</p>{/if}
      {#if view.incomplete || editing}
        <details bind:open={missing}><summary>Prix manquants <span class="mut">{plural(view.incomplete, 'recette')}</span></summary>
          {#if view.toCheck.length}<button class="btn wide" onclick={check}><Icon name="play" />Revoir les prix</button>{/if}
          {#if editing}
            <div class="head"><h2><CopyName name={editing.name} /></h2><button class="btn" onclick={() => (editing = null)}>Terminé</button></div>
            {#key editing.id}<PriceEditor id={editing.id} saved={live.bump} />{/key}
          {/if}
          {#each view.toCheck.filter((c) => c.item.id !== editing?.id).slice(0, whole ? undefined : 5) as { item, recipes } (item.id)}
            <div class="row"><ItemPic icon={item.icon} /><span class="grow"><CopyName name={item.name} /></span><span class="mut" title={plural(recipes, 'recette')}>×{recipes}</span>
              <button class="price none" aria-label={`Prix de ${item.name}`} onclick={() => (editing = item)}>prix ?</button></div>
          {/each}
          {#if view.toCheck.length > 5 && !whole}<button class="more" onclick={() => (whole = true)}>Voir plus</button>{/if}
        </details>
      {/if}
    {/if}
    <details><summary>Réglages</summary>
      <div class="row"><span class="grow">Compter la revente</span><Switch label="Compter la revente" on={goal.resale} change={(resale) => change({ resale })} /></div>
      <div class="row"><span class="grow">Exemplaires maximum</span>
        <Field label="Exemplaires par objet" value={String(goal.cap)} commit={(t) => number(t, 999, (cap) => ({ cap }))} /></div>
      <div class="row"><span class="grow">XP d'un événement (%)</span>
        <Field label="Bonus d'XP (%)" value={String(goal.bonus)} commit={(t) => number(t, 500, (bonus) => ({ bonus }), 0)} /></div>
      <div class="row"><span class="grow">Prix d'un pack métier</span>
        <span class="wide"><Field label="Prix d'un pack métier" small={false} mode="decimal" placeholder="aucun" value={goal.pack ? kamas(goal.pack) : ''} commit={pack} /></span></div>
    </details>
  {/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  .goal { grid-template-columns: 1fr 68px 58px; }
  span.wide { width: 104px; flex: none; }
  .wide :global(input) { width: 100%; }
  .perk { display: flex; align-items: center; gap: 8px; margin: 8px 0; color: var(--mut); }
  .perk.now { color: var(--ac); }
  .pack { margin: 6px 0; }
  .pack b { font-weight: 600; }
</style>
