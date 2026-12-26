<script lang="ts">
  import { backend, type AppState } from '../api'
  import type { Idea, IdeaFilter } from '../workshop'
  import { coefOf } from './coef'
  import { sells } from './demand'
  import Field from './Field.svelte'
  import { kamas, parsePrice, signed } from './format'
  import Frame from './Frame.svelte'
  import ItemPic from './ItemPic.svelte'
  import { changes } from './live.svelte'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  const start: IdeaFilter = { sort: 'profit', ready: false, budget: null, real: false }
  let filter = $state.raw<IdeaFilter>({ ...start, ...read() })
  let list = $state.raw<Idea[] | null>(null)
  let added = $state.raw<number[]>([])

  function read(): Partial<IdeaFilter> { try { return JSON.parse(localStorage.getItem('ideas') ?? '{}') } catch { return {} } }
  function change(more: Partial<IdeaFilter>) {
    filter = { ...filter, ...more }
    try { localStorage.setItem('ideas', JSON.stringify(filter)) } catch { /* choix perdu à la fermeture, sans gravité */ }
  }
  let filtered = $derived(filter.ready || filter.real || filter.budget !== null)
  // Ouverts au départ seulement : ils ne se referment pas sous la souris.
  // svelte-ignore state_referenced_locally
  const wasFiltered = filtered
  $effect(() => {
    void live.count
    const wanted = filter
    void backend.invoke<Idea[]>('craft_ideas', { filter: wanted }).then((l) => { if (wanted === filter) list = l ?? [] })
  })
  function budget(text: string) {
    const n = parsePrice(text)
    if (n === undefined) return false
    change({ budget: n })
  }
  async function shop(i: Idea) {
    await backend.invoke('craft_add_basket', { items: [[i.item.id, 1]] })
    added = [...added, i.item.id]
    live.bump()
  }
  const open = (i: Idea) => backend.invoke('open_on', { id: i.outlet === 'crush' ? 'crush' : 'craft', target: String(i.item.id) })
</script>

<Frame title="Idées de craft" state={app} pinned={app.settings.panels.ideas.pinned}>
  <div class="pick" role="radiogroup" aria-label="Classer par">
    <label><input type="radio" name="sort" checked={filter.sort === 'profit'} onchange={() => change({ sort: 'profit' })} />Bénéfice</label>
    <label><input type="radio" name="sort" checked={filter.sort === 'margin'} onchange={() => change({ sort: 'margin' })} />Rentabilité</label>
    <label title="D'après tes propres ventes"><input type="radio" name="sort" checked={filter.sort === 'selling'} onchange={() => change({ sort: 'selling' })} />Ce qui part</label>
  </div>
  <details open={wasFiltered}><summary>Filtres{filtered ? ' actifs' : ''}</summary>
    <label class="row"><span class="grow">Faisable avec mon stock</span><input type="checkbox" checked={filter.ready} onchange={(e) => change({ ready: e.currentTarget.checked })} /></label>
    <label class="row"><span class="grow">Prix HDV vus seulement</span><input type="checkbox" checked={filter.real} onchange={(e) => change({ real: e.currentTarget.checked })} /></label>
    <div class="row"><span class="grow">Dépense maximale par objet</span>
      <span class="wide"><Field label="Dépense maximale par objet" small={false} mode="decimal" placeholder="aucune" value={filter.budget === null ? '' : kamas(filter.budget)} commit={budget} /></span></div>
  </details>

  {#if list}
    <div class="list">
      {#each list as i (i.item.id)}
        <div class="idea">
          <ItemPic icon={i.item.icon} size={28} />
          <button class="link name" onclick={() => open(i)}>{i.item.name}</button>
          <b class="num gain">{i.estimated ? '≈ ' : ''}{signed(i.profit)}</b>
          <span class="all">{i.outlay === 0 ? 'Rien à acheter' : `Achète pour ${kamas(i.outlay)}`}, {i.outlet === 'crush' ? 'brise pour' : 'vends'} {kamas(i.income)}</span>
          {#if sells(i.demand)}<span class={['all', i.demand!.verdict === 'slow' ? 'slow' : 'mut']}>{sells(i.demand)}</span>{/if}
          <span class="mut">{signed(Math.round(i.margin / 100))} %, {i.job} niv. {i.item.level}{i.coef ? `, ${coefOf(i.coef)}` : ''}{i.ready ? `, ${kamas(i.ready)} faisable${i.ready > 1 ? 's' : ''} avec ton stock` : ''}{i.careful ? ', vendu plus cher en HDV, calcul prudent' : ''}{i.old ? ', prix anciens' : ''}</span>
          <button class="small-link right" disabled={added.includes(i.item.id)} aria-label={`Ajouter aux courses : ${i.item.name}`} onclick={() => shop(i)}>{added.includes(i.item.id) ? 'ajouté' : '+ courses'}</button>
        </div>
      {:else}
        <p class="empty">{#if filtered}<b>Aucun craft rentable avec ces filtres.</b>Retire un filtre pour en voir plus.{:else}<b>Pas encore assez de prix</b>Fais défiler la liste de l'HDV : les idées arrivent au fur et à mesure.{/if}</p>
      {/each}
    </div>
    {#if filter.sort === 'selling' && list.length && !list.some((i) => sells(i.demand))}<p class="mut">Tu n'as pas encore vendu assez de ces objets pour savoir ce qui part : c'est l'ordre du bénéfice. Il faut 3 lots suivis du même objet.</p>{/if}
    {#if list.length}<p class="mut">Bénéfice par fabrication, après taxe. Le stock est compté à sa valeur. ≈ : d'après des prix moyens, à vérifier en HDV avant de te lancer.</p>{/if}
  {/if}
</Frame>

<style>
  p { margin: 8px 0 0; }
  .wide { width: 104px; flex: none; }
  .wide :global(input) { width: 100%; }
  .idea { display: grid; grid-template-columns: 28px 1fr auto; gap: 1px 8px; align-items: baseline; padding: 8px 0; border-bottom: 1px solid var(--line); }
  .name { font-weight: 600; font-size: 15px; }
  .gain { color: var(--ac); font-size: 17px; font-weight: 600; text-align: right; }
  .all { grid-column: 2 / -1; }
  .idea > :global(.pic) { grid-row: 1 / span 3; align-self: start; margin-top: 3px; }
  .slow { color: var(--warn); font-size: 13px; }
  .right { justify-self: end; }
</style>
