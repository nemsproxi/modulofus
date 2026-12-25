<script lang="ts">
  import { SvelteSet } from 'svelte/reactivity'
  import { backend, type AppState } from '../api'
  import { copy, toast } from './CopyName.svelte'
  import Input from './Field.svelte'
  import { kamas, parseCount, plural } from './format'
  import Frame from './Frame.svelte'
  import { circuit, type Field, fields, jobs, length, resources } from './harvest'
  import { changes, onTarget } from './live.svelte'
  import { copyChoice, elsewhere, hopsOf, route, spot } from './world'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  const saved = read()
  const picked = new SvelteSet<number>(saved.picked ?? [])
  let most = $state(saved.most ?? 30)
  let job = $state(saved.job ?? jobs[0])
  let zone = $state.raw<Field | null>(null)
  let step = $state(-1)
  let prices = $state.raw(new Map<number, number>())

  function read(): { picked?: number[]; most?: number; job?: string } { try { return JSON.parse(localStorage.getItem('harvest') ?? '{}') } catch { return {} } }
  function save() { try { localStorage.setItem('harvest', JSON.stringify({ picked: [...picked], most, job })) } catch { /* sans gravité */ } }
  $effect(() => {
    void live.count
    void backend.invoke<[number, number | null, number | null][]>('craft_worth', { items: resources.map((r) => r.id) })
      .then((l) => (prices = new Map((l ?? []).filter((r) => r[1] !== null).map(([id, sale]) => [id, sale!]))))
  })
  let found = $derived(fields(picked))
  let loop = $derived(zone ? circuit(zone.stops, most) : [])
  let box = $derived.by(() => {
    const [xs, ys] = [loop.map((p) => p.x), loop.map((p) => p.y)]
    const [x, y] = [Math.min(...xs), Math.min(...ys)]
    return { x, y, w: Math.max(...xs) - x + 1, h: Math.max(...ys) - y + 1 }
  })
  let top = $derived(Math.max(1, ...loop.map((p) => p.count)))
  function toggle(id: number) {
    if (!picked.delete(id)) picked.add(id)
    zone = null
    save()
  }
  function open(z: Field) { zone = z; step = -1 }
  onTarget((name) => { const r = resources.find((r) => r.name === name); if (r) { picked.clear(); picked.add(r.id); job = r.job; zone = null } })
  function go(i: number) {
    step = i
    const p = spot(loop[i].x, loop[i].y, loop[i].world)
    const { space, mode } = copyChoice()
    // Le zaap ne sert qu'à rejoindre la zone.
    void copy(route(p, space, i === 0 ? hopsOf(mode) : 0), elsewhere(p) && `, à utiliser une fois dans ${elsewhere(p)}`)
  }
</script>

<Frame title="Récolte" state={app} pinned={app.settings.panels.harvest.pinned}>
  {#if zone}
    <div class="head"><h2>{zone.name}</h2><button class="small-link" onclick={() => (zone = null)}>Zones</button></div>
    <p class="mut">{plural(loop.length, 'carte')}, {plural(loop.reduce((s, p) => s + p.count, 0), 'ressource')}, boucle de {plural(length(loop), 'déplacement')}{zone.world === 'intérieur' ? ', en intérieur ou sous terre' : ''}</p>
    <svg viewBox="{box.x - 0.6} {box.y - 0.6} {box.w + 0.2} {box.h + 0.2}" role="img" aria-label="Circuit dans {zone.name}">
      <polygon points={loop.map((p) => `${p.x},${p.y}`).join(' ')} />
      {#each loop as p, i (i)}<circle cx={p.x} cy={p.y} r={0.16 + 0.24 * Math.sqrt(p.count / top)} class={{ now: i === step, done: i < step }}><title>{p.x},{p.y} : {p.count}</title></circle>{/each}
    </svg>
    <div class="buttons"><button class="btn" onclick={() => go((step + 1) % loop.length)}>{step < 0 ? 'Copier le départ' : `Copier la suite (${((step + 1) % loop.length) + 1}/${loop.length})`}</button></div>
    <div class="row"><span class="grow">Cartes au plus</span><Input label="Cartes au plus" value={String(most)} commit={(t) => { const n = parseCount(t, 2, 80); if (n === null) return false; most = n; step = -1; save() }} /></div>
    {#each loop as p, i (i)}
      <button class={['row result link', { now: i === step }]} onclick={() => go(i)}><span class="mut n">{i + 1}</span><span class="grow">{p.x},{p.y}</span><span class="mut">{plural(p.count, 'ressource')}</span></button>
    {/each}
    <p class="mut">Ordre calculé en cartes, sans tenir compte des murs. Les cartes trop isolées sont laissées de côté.</p>
  {:else}
    <div role="tablist" class="tabs">
      {#each jobs as j (j)}<button role="tab" aria-selected={job === j} onclick={() => { job = j; save() }}>{j}</button>{/each}
    </div>
    <div class="chips">
      {#each resources.filter((r) => r.job === job) as r (r.id)}
        <button class="chip" aria-pressed={picked.has(r.id)} onclick={() => toggle(r.id)}>{r.name} <span class="mut">{r.level}{prices.has(r.id) ? `, ${kamas(prices.get(r.id)!)} k` : ''}</span></button>
      {/each}
    </div>
    {#each found.slice(0, 40) as z (z.key)}
      <button class="row result link" onclick={() => open(z)}><span class="grow">{z.name}{elsewhere(spot(0, 0, z.world)) ? ` (${z.world})` : ''}</span><span class="mut">{z.count} sur {plural(z.stops.length, 'carte')}</span></button>
    {:else}<p class="mut">Choisis une ou plusieurs ressources : les zones les plus fournies s'affichent, avec un circuit prêt à suivre.</p>{/each}
  {/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  .head { display: flex; align-items: baseline; gap: 10px; }
  h2 { flex: 1; margin: 4px 0 0; font-size: 18px; }
  p { margin: 4px 0; }
  .result { width: 100%; }
  .n { min-width: 24px; }
  .row.now { color: var(--ac); }
  .chips { display: flex; flex-wrap: wrap; gap: 6px; margin: 8px 0; }
  .chip { padding: 3px 9px; border: 1px solid var(--line); border-radius: 4px; background: none; color: inherit; font: inherit; font-size: 13px; cursor: pointer; }
  .chip[aria-pressed='true'] { border-color: var(--ac); color: var(--ac); }
  svg { display: block; width: 100%; max-height: 230px; margin: 8px 0; }
  polygon { fill: none; stroke: var(--line); stroke-width: 0.12; stroke-linejoin: round; }
  circle { fill: var(--mut); }
  circle.done { opacity: 0.4; }
  circle.now { fill: var(--ac); }
</style>
