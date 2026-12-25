<script lang="ts">
  import { backend, type AppState } from '../api'
  import type { Idea, IdeaFilter } from '../workshop'
  import Field from './Field.svelte'
  import { kamas, parsePrice, signed } from './format'
  import Frame from './Frame.svelte'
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
  <div class="row" role="radiogroup" aria-label="Classer par">
    <label><input type="radio" name="sort" checked={filter.sort === 'profit'} onchange={() => change({ sort: 'profit' })} /> Bénéfice</label>
    <label><input type="radio" name="sort" checked={filter.sort === 'margin'} onchange={() => change({ sort: 'margin' })} /> Rentabilité</label>
  </div>
  <label class="row"><span class="grow">Faisable avec mon stock</span><input type="checkbox" checked={filter.ready} onchange={(e) => change({ ready: e.currentTarget.checked })} /></label>
  <label class="row"><span class="grow">Prix HDV vus seulement</span><input type="checkbox" checked={filter.real} onchange={(e) => change({ real: e.currentTarget.checked })} /></label>
  <div class="row"><span class="grow">Dépense maximale par objet</span>
    <span class="wide"><Field label="Dépense maximale par objet" small={false} mode="decimal" placeholder="aucune" value={filter.budget === null ? '' : kamas(filter.budget)} commit={budget} /></span></div>

  {#if list}
    {#each list as i (i.item.id)}
      <div class="idea">
        <button class="link name" onclick={() => open(i)}>{i.item.name}</button>
        <b class="num gain">{i.estimated ? '≈ ' : ''}{signed(i.profit)}</b>
        <span class="mut">{i.job}, niv. {i.item.level}. {i.outlet === 'crush' ? 'À briser' : 'À vendre'} : {kamas(i.income)}<br />
          {i.outlay === 0 ? 'Rien à acheter' : `À acheter : ${kamas(i.outlay)}`}{i.ready ? `, ${kamas(i.ready)} faisable${i.ready > 1 ? 's' : ''} avec ton stock` : ''}
          {#if i.careful}<br />Vendu plus cher en HDV, calcul prudent{/if}{#if i.old}<br />Prix anciens{/if}</span>
        <span class="side"><span class="mut num">{signed(Math.round(i.margin / 100))} %</span>
          <button class="small-link" disabled={added.includes(i.item.id)} aria-label={`Ajouter aux courses : ${i.item.name}`} onclick={() => shop(i)}>{added.includes(i.item.id) ? 'ajouté' : '+ courses'}</button></span>
      </div>
    {:else}
      <p class="mut">{filter.ready || filter.real || filter.budget !== null ? 'Aucun craft rentable avec ces filtres.' : "Pas encore assez de prix. Fais défiler la liste de l'HDV : les idées arrivent au fur et à mesure."}</p>
    {/each}
    {#if list.length}<p class="mut">Bénéfice par fabrication, après taxe. Le stock est compté à sa valeur. ≈ : d'après des prix moyens, à vérifier en HDV avant de te lancer.</p>{/if}
  {/if}
</Frame>

<style>
  label { display: flex; align-items: center; gap: 6px; }
  [role='radiogroup'] label { margin-right: 12px; }
  .wide { width: 104px; flex: none; }
  .wide :global(input) { width: 100%; }
  .idea { display: grid; grid-template-columns: 1fr auto; gap: 0 10px; padding: 7px 0; border-bottom: 1px solid var(--line); }
  .name { font-weight: 650; }
  .gain { color: var(--ac); text-align: right; }
  .side { display: grid; justify-items: end; align-content: start; gap: 4px; }
</style>
