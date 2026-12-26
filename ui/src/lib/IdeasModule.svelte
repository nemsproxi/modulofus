<script lang="ts">
  import { backend, type AppState } from '../api'
  import type { Idea, IdeaFilter } from '../workshop'
  import BatchPanel from './BatchPanel.svelte'
  import { stale } from './coef'
  import { sells, slow } from './demand'
  import Facts from './Facts.svelte'
  import Few from './Few.svelte'
  import Field from './Field.svelte'
  import { ago, kamas, parsePrice, percent, signed } from './format'
  import Frame from './Frame.svelte'
  import Line from './Line.svelte'
  import ListenHelp from './ListenHelp.svelte'
  import { changes, onTarget } from './live.svelte'
  import { old, outlets } from './marks'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  const start: IdeaFilter = { sort: 'profit', ready: false, budget: null, real: false }
  let filter = $state.raw<IdeaFilter>({ ...start, ...read() })
  let list = $state.raw<Idea[] | null>(null)
  let added = $state.raw<number[]>([])
  let batch = $state(false)
  onTarget((target) => { if (target === 'batch') batch = true })

  function read(): Partial<IdeaFilter> { try { return JSON.parse(localStorage.getItem('ideas') ?? '{}') } catch { return {} } }
  function change(more: Partial<IdeaFilter>) {
    filter = { ...filter, ...more }
    try { localStorage.setItem('ideas', JSON.stringify(filter)) } catch { /* choix perdu à la fermeture, sans gravité */ }
  }
  let filtered = $derived(filter.ready || filter.real || filter.budget !== null)
  // Ouverts au départ seulement : ils ne se referment pas sous la souris.
  // svelte-ignore state_referenced_locally
  let filtering = $state(filtered)
  let opened = $state<string | number | null>(null)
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

<Frame title="Idées de craft" state={app} pinned={app.settings.panels.ideas.pinned}
  help="Fournée du jour : ce que tes ventes peuvent absorber, moins ce que tu as déjà, d'après tes prix du jour et avec la moitié de tes kamas au plus. Bénéfice par fabrication, après taxe, ton stock compté à sa valeur. ≈ : prix moyen, à vérifier en HDV. « Ce qui part » suit tes propres ventes.">
  <BatchPanel state={app} bind:open={batch} ready={!!list?.length} />
  {#if !batch || !list?.length}
    <div class="pick" role="radiogroup" aria-label="Classer par">
      <label><input type="radio" name="sort" checked={filter.sort === 'profit'} onchange={() => change({ sort: 'profit' })} />Bénéfice</label>
      <label><input type="radio" name="sort" checked={filter.sort === 'margin'} onchange={() => change({ sort: 'margin' })} />Rentabilité</label>
      <label title="D'après tes propres ventes"><input type="radio" name="sort" checked={filter.sort === 'selling'} onchange={() => change({ sort: 'selling' })} />Ce qui part</label>
    </div>
    <details bind:open={filtering}><summary>Filtres{filtered ? ' actifs' : ''}</summary>
      <label class="row"><span class="grow">Avec mon stock</span><input type="checkbox" aria-label="Faisable avec mon stock" checked={filter.ready} onchange={(e) => change({ ready: e.currentTarget.checked })} /></label>
      <label class="row"><span class="grow" title="Sans les prix moyens">Prix HDV seulement</span><input type="checkbox" aria-label="Prix HDV vus seulement" checked={filter.real} onchange={(e) => change({ real: e.currentTarget.checked })} /></label>
      <div class="row"><span class="grow">Dépense maximale</span>
        <span class="wide"><Field label="Dépense maximale par objet" small={false} mode="decimal" placeholder="aucune" value={filter.budget === null ? '' : kamas(filter.budget)} commit={budget} /></span></div>
    </details>

    {#if list}
      {#if filter.sort === 'selling' && list.length && !list.some((i) => sells(i.demand))}<p class="mut">Pas assez de ventes : trié par bénéfice</p>{/if}
      <Few {list} by={(i) => i.item.id}>
        {#snippet children(i)}
          <Line key={i.item.id} bind:opened icon={i.item.icon} name={i.item.name} value={`${i.estimated ? '≈ ' : ''}${signed(i.profit)}`} good
            tag={stale(i.coef) ? 'à vérifier' : slow(i.demand)} marks={[old(i.old)]} sign={outlets[i.outlet].icon}
            line={`${outlets[i.outlet].name} ${kamas(i.income)}${i.outlay ? ` pour ${kamas(i.outlay)}` : ', rien à acheter'}`}>
            <Facts list={[
              ['Rentabilité', `${signed(Math.round(i.margin / 100))} %`],
              ['Métier', `${i.job} niv. ${i.item.level}`],
              ['Faisable', i.ready > 0 && `${kamas(i.ready)} avec ton stock`],
              ['Ventes', sells(i.demand), i.demand?.verdict === 'slow'],
              ['Coefficient', i.coef && `${percent(i.coef.value)} ${ago(i.coef.at)}`, stale(i.coef)],
              ['Prudence', i.careful && 'Vendu plus cher en HDV'],
            ]} />
            <div class="do">
              <button class="btn" onclick={() => open(i)}>Voir la fiche</button>
              <button class="btn" disabled={added.includes(i.item.id)} aria-label={`Ajouter aux courses : ${i.item.name}`} onclick={() => shop(i)}>{added.includes(i.item.id) ? 'Ajouté' : 'Aux courses'}</button>
            </div>
          </Line>
        {/snippet}
      </Few>
      {#if !list.length}
        {#if filtered}<p class="empty"><b>Rien avec ces filtres</b></p><button class="btn wide" onclick={() => { change({ ready: false, real: false, budget: null }); filtering = false }}>Retirer les filtres</button>
        {:else}<p class="empty"><b>Pas encore assez de prix</b></p><ListenHelp state={app} />{/if}
      {/if}
    {/if}
  {/if}
</Frame>

<style>
  span.wide { width: 104px; flex: none; }
  .wide :global(input) { width: 100%; }
</style>
