<script lang="ts">
  import { SvelteSet } from 'svelte/reactivity'
  import { backend, type AppState } from '../api'
  import { copy, toast } from './CopyName.svelte'
  import Input from './Field.svelte'
  import { kamas, parseCount, plural } from './format'
  import Few from './Few.svelte'
  import Frame from './Frame.svelte'
  import Icon from './Icon.svelte'
  import { circuit, type Field, fields, fieldWorth, jobs, length, resources } from './harvest'
  import { changes, onTarget } from './live.svelte'
  import { clock, hourly, note, pace } from './pace'
  import { command, elsewhere, spot } from './place'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  const saved = read()
  const picked = new SvelteSet<number>(saved.picked ?? [])
  let most = $state(saved.most ?? 30)
  let job = $state(saved.job ?? jobs[0])
  let zone = $state.raw<Field | null>(null)
  let step = $state(-1)
  let prices = $state.raw(new Map<number, number>())
  /** Départ du tour en cours. */
  let started = 0
  let laps = $state(0)

  function read(): { picked?: number[]; most?: number; job?: string } { try { return JSON.parse(localStorage.getItem('harvest') ?? '{}') } catch { return {} } }
  function save() { try { localStorage.setItem('harvest', JSON.stringify({ picked: [...picked], most, job })) } catch { /* sans gravité */ } }
  $effect(() => {
    void live.count
    void backend.invoke<[number, number | null, number | null][]>('craft_worth', { items: resources.map((r) => r.id) })
      .then((l) => (prices = new Map((l ?? []).filter((r) => r[1] !== null).map(([id, sale]) => [id, sale!]))))
  })
  let found = $derived(fields(picked))
  /** Choix des ressources ouvert. Une fois fait, il laisse la place aux zones. */
  let choosing = $state(!picked.size)
  let full = $state(false)
  let loop = $derived(zone ? circuit(zone.stops, most) : [])
  /** Dessin en points d'écran : les textes gardent leur taille quelle que soit la zone. */
  const WIDE = 302, HIGH = 206, LEFT = 32, TOP = 24, PAD = 12
  let map = $derived.by(() => {
    const [xs, ys] = [loop.map((p) => p.x), loop.map((p) => p.y)]
    const [x, y, w, h] = [Math.min(...xs), Math.min(...ys), Math.max(...xs) - Math.min(...xs), Math.max(...ys) - Math.min(...ys)]
    const cell = Math.min((WIDE - LEFT - 2 * PAD) / (w || 1), (HIGH - TOP - 2 * PAD) / (h || 1), 38)
    const left = LEFT + PAD + (WIDE - LEFT - 2 * PAD - w * cell) / 2
    const marks = (from: number, size: number, room: number) => {
      const every = [1, 2, 5, 10, 20, 50].find((n) => n * cell >= room) ?? 100
      return Array.from({ length: size + 1 }, (_, i) => from + i).filter((n) => n % every === 0)
    }
    return { px: (n: number) => left + (n - x) * cell, py: (n: number) => TOP + PAD + (n - y) * cell, height: TOP + 2 * PAD + h * cell, dot: Math.min(cell * 0.4, 11), cols: marks(x, w, 26), rows: marks(y, h, 17) }
  })
  const line = (stops: typeof loop) => stops.map((p) => `${map.px(p.x)},${map.py(p.y)}`).join(' ')
  let top = $derived(Math.max(1, ...loop.map((p) => p.count)))
  function toggle(id: number) {
    if (!picked.delete(id)) picked.add(id)
    save()
  }
  function open(z: Field) { zone = z; step = -1; started = 0; full = false }
  // Un autre choix de ressources ou de cartes fait un autre tour.
  let lap = $derived(zone ? `récolte|${zone.key}|${[...picked].sort((a, b) => a - b).join(',')}|${loop.length}` : '')
  let speed = $derived(laps >= 0 && lap ? pace(lap) : null)
  let worth = $derived(zone ? fieldWorth(picked, zone.key, loop, prices) : null)
  /** Le nom d'une ressource, puis « > » si le trajet vers son départ vient d'être copié. */
  onTarget((target) => {
    const [name, gone] = target.split('>')
    const r = resources.find((r) => r.name === name)
    if (!r) return
    picked.clear()
    picked.add(r.id)
    ;[job, choosing, zone] = [r.job, false, null]
    // La zone la plus fournie d'abord ; les autres sont à un clic.
    if (found[0]) open(found[0])
    if (zone && gone !== undefined) [step, started] = [0, Date.now()]
  })
  /** La carte en cours et les suivantes ; toutes sur demande. */
  const SHOWN = 5
  let from = $derived(full ? 0 : Math.max(0, Math.min(step, loop.length - SHOWN)))
  /** « Bois de » se répète à chaque ligne des bûcherons. */
  const short = (name: string) => name.replace(/^Bois (?:de |d')/, '')
  const cost = (id: number) => (prices.has(id) ? `, ${kamas(prices.get(id)!)} kamas` : '')
  /** Seul le bouton « suite » fait un vrai tour : un clic dans la liste saute des cartes. */
  function next() {
    const i = (step + 1) % loop.length
    if (i === 0) {
      if (started && step === loop.length - 1) { note(lap, Date.now() - started); laps += 1 }
      started = Date.now()
    }
    go(i)
  }
  function go(i: number) {
    if (i !== (step + 1) % loop.length) started = 0
    step = i
    const p = spot(loop[i].x, loop[i].y, loop[i].world)
    void copy(command(p), elsewhere(p) && `, à utiliser une fois dans ${elsewhere(p)}`)
  }
</script>

<Frame title="Récolte" state={app} pinned={app.settings.panels.harvest.pinned}
  help="Le gain compte 1 ressource par récolte, donc un minimum. Le temps se mesure tout seul avec le bouton du haut. Le tour ne tient pas compte des murs et laisse de côté les cartes trop isolées.">
  {#if zone}
    <div class="head"><h2>{zone.name}</h2><button class="small-link" onclick={() => (zone = null)}>Zones</button></div>
    <p class="mut">{plural(loop.length, 'carte')}, {plural(loop.reduce((s, p) => s + p.count, 0), 'ressource')}{zone.world === 'intérieur' ? ', en intérieur' : ''}</p>
    <svg viewBox="0 0 {WIDE} {map.height}" role="img" aria-label="Circuit dans {zone.name}">
      {#each map.cols as n (n)}<path class="grid" d="M{map.px(n)} {TOP}V{map.height}" /><text x={map.px(n)} y="16" text-anchor="middle">{n}</text>{/each}
      {#each map.rows as n (n)}<path class="grid" d="M{LEFT} {map.py(n)}H{WIDE}" /><text x={LEFT - 5} y={map.py(n) + 4.5} text-anchor="end">{n}</text>{/each}
      <polygon points={line(loop)} />
      {#each loop as p, i (i)}<circle cx={map.px(p.x)} cy={map.py(p.y)} r={Math.max(3, map.dot * (0.55 + 0.45 * Math.sqrt(p.count / top)))} class={{ done: i < step }}><title>{p.x},{p.y} : {p.count}</title></circle>{/each}
      {#if step >= 0}<g class="me" style:transform="translate({map.px(loop[step].x)}px, {map.py(loop[step].y)}px)"><circle class="now" r={Math.max(4, map.dot)} /><circle class="halo" r={Math.max(4, map.dot) + 4} /></g>{/if}
    </svg>
    <button class="btn main" onclick={next}>
      {#key step}<span class={{ 'now-in': step >= 0 }}><Icon name={step >= 0 && toast.text ? 'check' : 'copy'} /></span>{/key}
      {step < 0 ? 'Copier le départ' : `Copier la suite (${((step + 1) % loop.length) + 1}/${loop.length})`}<b aria-hidden="true">{loop[(step + 1) % loop.length].x},{loop[(step + 1) % loop.length].y}</b></button>
    <div>
      {#each loop.slice(from, full ? undefined : from + SHOWN) as p, k (from + k)}
        {let i = $derived(from + k)}
        <button class={['row go stop', { now: i === step }]} aria-label={`Carte ${i + 1} : ${p.x},${p.y}, ${plural(p.count, 'ressource')}`} aria-current={i === step ? 'step' : undefined} onclick={() => go(i)}><span class="mut n">{i + 1}</span><span class="num at">{p.x},{p.y}</span><span class="grow mut">{i === step ? 'copiée' : ''}</span><span class={['num', { mut: i !== step }]} title={plural(p.count, 'ressource')}>{p.count}</span></button>
      {/each}
    </div>
    {#if loop.length > SHOWN}<button class="more" aria-expanded={full} onclick={() => (full = !full)}>{full ? 'Seulement les prochaines' : `Voir les ${loop.length} cartes`}</button>{/if}
    {#if worth?.value}
      <div class="tiles">
        <div><span>Par tour, min.</span><b>{kamas(worth.value)}</b></div>
        <div><span>Par heure</span>{#key laps}<b class="bump">{speed ? kamas(hourly(worth.value, speed.ms)) : 'à mesurer'}</b>{/key}</div>
        {#if speed}<div title={`Moyenne sur ${speed.tries}`}><span>Un tour</span><b>{clock(speed.ms)}</b></div>{/if}
      </div>
      {#if worth.unknown}<p class="mut">{worth.unknown} prix manquant{worth.unknown > 1 ? 's' : ''}</p>{/if}
    {/if}
    <div class="row"><span class="grow">Cartes au plus</span><Input label="Cartes au plus" value={String(most)} commit={(t) => { const n = parseCount(t, 2, 80); if (n === null) return false; most = n; step = -1; started = 0; save() }} /></div>
  {:else if choosing}
    <div role="tablist" class="tabs">
      {#each jobs as j (j)}<button role="tab" aria-selected={job === j} onclick={() => { job = j; save() }}>{j}</button>{/each}
    </div>
    {#if !picked.size}<p class="mut">Que veux-tu récolter ?</p>{/if}
    <div class="cells">
      {#each resources.filter((r) => r.job === job) as r (r.id)}
        <button class="cell" aria-pressed={picked.has(r.id)} aria-label={`${r.name}, niveau ${r.level}${cost(r.id)}`} onclick={() => toggle(r.id)}>{short(r.name)}<small>niv. {r.level}{#if prices.has(r.id)}<b>{kamas(prices.get(r.id)!)}</b>{/if}</small></button>
      {/each}
    </div>
    {#if picked.size}<div class="ready"><button class="btn main" onclick={() => (choosing = false)}>Voir les zones<b>{found.length}</b></button></div>{/if}
  {:else}
    <div class="chips">
      {#each resources.filter((r) => picked.has(r.id)) as r (r.id)}<button class="chip" aria-label={`Retirer : ${r.name}`} title="Retirer" onclick={() => toggle(r.id)}>{short(r.name)}<Icon name="close" /></button>{/each}
      <button class="chip other" onclick={() => (choosing = true)}>{picked.size ? 'Changer' : 'Choisir des ressources'}</button>
    </div>
    <Few list={found.slice(0, 40)} most={8} by={(z) => z.key}>
      {#snippet children(z)}
        <button class="row go zone" title={plural(z.count, 'ressource')} onclick={() => open(z)}><span class="grow"><span class="cut">{z.name}{elsewhere(spot(0, 0, z.world)) ? ` (${z.world})` : ''}</span><span class="mut">{plural(z.stops.length, 'carte')}</span></span><b class="num">{kamas(z.count)}</b></button>
      {/snippet}
    </Few>
    {#if !found.length}<p class="empty"><b>Aucune ressource choisie</b></p>{/if}
  {/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  svg { display: block; width: 100%; margin: 8px 0; background: var(--field); }
  polygon { fill: none; stroke: var(--off); stroke-width: 3; stroke-linejoin: round; }
  .grid { stroke: var(--line); }
  text { font-size: 13px; fill: var(--mut); font-variant-numeric: tabular-nums; }
  circle { fill: var(--mut); stroke: var(--field); stroke-width: 1.5; }
  circle.done { fill: var(--off); }
  .me { transition: transform .22s cubic-bezier(.3, 0, .2, 1); }
  .me .now { fill: var(--h); stroke: none; }
  .me .halo { fill: none; stroke: var(--h); stroke-width: 2; }
  .stop.now { color: var(--h); font-weight: 600; }
  .stop.now .mut { color: inherit; }
  .n { min-width: 20px; }
  .at { min-width: 56px; }
  .cells { display: grid; grid-template-columns: 1fr 1fr; gap: 2px; }
  .cell { min-height: 44px; padding: 4px 8px 4px 10px; line-height: 1.2; background: var(--field); transition: background .12s, color .12s, box-shadow .12s; }
  .cell:hover { background: var(--lift); }
  .cell small { display: flex; justify-content: space-between; font-size: 13px; color: var(--mut); }
  .cell small b { font-weight: 400; color: var(--h); }
  .cell[aria-pressed='true'] { background: var(--h); color: var(--hink); font-weight: 600; }
  .cell[aria-pressed='true'] :is(small, b) { color: inherit; font-weight: 400; }
  .ready { position: sticky; bottom: -12px; margin-top: 6px; padding: 0 0 4px; background: var(--bg); animation: arrive .16s ease-out; }
  .chips { display: flex; flex-wrap: wrap; gap: 4px; margin: 6px 0 4px; }
  .chip { display: flex; align-items: center; gap: 6px; min-height: var(--one); padding: 3px 10px; background: var(--h); color: var(--hink); font-weight: 600; border-radius: 3px; }
  .chip :global(.ic) { width: 12px; height: 12px; stroke-width: 2.6; }
  .chip.other { background: var(--field); color: var(--ink); font-weight: 400; }
  .chip.other:hover { background: var(--lift); }
  .zone { min-height: var(--two); line-height: 1.3; }
  .zone b { font-size: 16px; font-weight: 600; }
</style>
