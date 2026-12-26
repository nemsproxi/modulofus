<script lang="ts" module>
  import type { Step } from '../workshop'
  import type { Place } from './world'

  /** À qui rendre la main : au jeu, à la fenêtre d'avant, ou à celle qui vient d'être ouverte. */
  export type Back = 'game' | 'before' | 'opened'
  /** Lieux et conseils de la dernière ouverture : la fenêtre a tout de suite sa hauteur, les nouveaux arrivent aussitôt. */
  let lastPlaces: Place[] = []
  let lastSteps: Step[] = []
</script>

<script lang="ts">
  import { onMount, tick, untrack } from 'svelte'
  import { type AppState, backend, type ModuleId } from '../api'
  import { type Action, actions, quick } from './actions'
  import { loot, quests } from 'virtual:noms'
  import { dungeons } from './dungeons'
  import { departure, resources } from './harvest'
  import type { Item, Round } from '../workshop'
  import { copy, toast } from './CopyName.svelte'
  import { kamas, signed } from './format'
  import Icon from './Icon.svelte'
  import type { IconName } from './icons'
  import ItemPic from './ItemPic.svelte'
  import { readKept } from './kept'
  import { gains } from './marks'
  import { type Desk, spoken } from './desk'
  import { placeOf } from './modules'
  import { changes, onTarget } from './live.svelte'
  import { places as doneIn, run as doStep, show, todo } from './todo'
  import { byKey, command, elsewhere, fold, key, MINE, search } from './world'
  import { spot } from './place'

  /** `leave` : ce que fait la fenêtre une fois un résultat choisi. `stay` : les quêtes s'ouvrent dans cette même fenêtre. */
  let { state: app, leave: done, stay = false }: { state: AppState; leave: (to: Back) => Promise<unknown>; stay?: boolean } = $props()
  interface Result {
    id: string; name: string; detail: string; icon: IconName; tone: string; run: () => Promise<unknown>
    /** Ce que fait Entrée. */
    verb: string; rank?: number
    /** Objet dont montrer l'image, et le prix si c'est lui le résultat. */
    item?: number; pic?: number; priced?: boolean
    /** Un conseil : son geste et ce qu'il rapporte. */
    sign?: IconName; value?: string
    /** Où trouver cet objet, et ce que ça fait. */
    where?: () => Promise<unknown>; whereVerb?: string
  }
  interface Detail { id: number; icon: number; market: number | null; average: number | null; craft: number | null; profit?: number | null; crush?: number | null; stock?: number }
  const live = changes()
  const EACH = 6
  /** Lignes montrées d'abord. */
  const MOST = 8
  let query = $state('')
  let items = $state.raw<Item[]>([])
  let mine = $state.raw<Place[]>([])
  let usual = $state.raw(lastPlaces)
  /** -1 : rien de choisi, Entrée ne fait rien. */
  let at = $state(-1)
  let field: HTMLInputElement
  let round = $state.raw<Round | null>(null)
  let whole = $state(false)
  /** Pourquoi rien n'a été lancé. */
  let trouble = $state('')

  $effect(() => {
    void live.count
    void backend.invoke<Desk>('desk_get').then((d) => {
      mine = (d?.places ?? []).map((p) => ({ ...p, kind: MINE, zone: '', world: '', level: 0 }))
      usual = lastPlaces = [...mine, ...(d?.favorites ?? []).flatMap((k) => byKey.get(k) ?? [])]
    })
  })
  $effect(() => {
    void live.count
    void backend.invoke<Round | null>('round_get').then((r) => (round = r ?? null))
  })
  let steps = $state.raw(lastSteps)
  // Une fois par ouverture : ce classement lit toutes les recettes.
  onMount(() => { if (!stay) void todo(app).then((s) => (steps = lastSteps = s), () => (steps = lastSteps = [])) })
  /** Objets de la recherche en cours : Entrée les attend. */
  let asked: Promise<unknown> = Promise.resolve()
  $effect(() => {
    const text = query
    ;[whole, trouble] = [false, '']
    at = text.trim() ? 0 : -1
    if (!text.trim()) { items = []; return }
    asked = backend.invoke<Item[]>('craft_search', { text, craftable: false }).then((r) => { if (text === query) items = r ?? [] }, () => {})
  })
  onTarget(() => { query = ''; field.focus() })

  const goTo = (id: ModuleId, target: string) => async () => {
    await backend.invoke('open_on', { id, target })
    // Une quête s'ouvre dans cette même fenêtre.
    if (!stay || placeOf(id)?.pane.id !== 'search') await leave('opened')
  }
  async function leave(to: Back = 'game') {
    query = ''
    await done(to)
  }
  const go = (p: Place) => async () => {
    await copy(command(p), elsewhere(p) && `, à utiliser une fois dans ${elsewhere(p)}`)
    await leave()
    if (!stay) await tell({ big: 'Trajet copié', line: elsewhere(p) ? `À utiliser dans ${elsewhere(p)}` : p.name })
  }
  /** Une ressource : le trajet vers la zone la plus fournie est copié, et son circuit s'ouvre. */
  const gather = (crop: { id: number; name: string }) => async () => {
    const from = departure(crop.id)
    if (!from) return goTo('harvest', crop.name)()
    const p = spot(from.x, from.y, from.world)
    await copy(command(p), elsewhere(p) && `, à utiliser une fois dans ${elsewhere(p)}`)
    await goTo('harvest', `${crop.name}>`)()
    if (!stay) await tell({ big: 'Trajet copié', line: elsewhere(p) ? `À utiliser dans ${elsewhere(p)}` : crop.name })
  }
  /** Fenêtre refermée : le résultat se lit près de la souris. */
  const tell = (what: unknown) => backend.invoke('tell', { what }).catch(() => {})
  const act = ({ does }: Action) => async () => {
    trouble = ''
    try {
      if ('type' in does) { query = does.type; field.focus(); return }
      if ('open' in does) return await goTo(does.open, does.target ?? '')()
      if ('drawer' in does) { await backend.invoke('open_drawer', { name: does.drawer }); return await leave('opened') }
      if ('activate' in does) { await backend.invoke('activate', { id: does.activate }); return await leave('opened') }
      if ('timer' in does) {
        // Coupé, le module ne sonnerait pas.
        if (!app.settings.panels.timers.enabled) await backend.invoke('set_enabled', { id: 'timers', on: true })
        await backend.invoke('desk_change', { change: { addTimer: does.timer } })
        await leave()
        return await tell({ big: spoken(does.timer.seconds), line: does.timer.text === 'Minuteur' ? 'Minuteur lancé' : does.timer.text })
      }
      if (does.round === 'sell') await backend.invoke('round_sell', { kept: readKept() })
      else await backend.invoke(`round_${does.round}`)
      round = (await backend.invoke<Round | null>('round_get')) ?? null
      if (!round && does.round === 'buy') { trouble = 'Ta liste de courses est vide'; return }
      await leave()
      if (does.round !== 'stop') await tell({ leg: round?.legs[0] ?? null, who: round?.who ?? undefined })
    } catch (e) { trouble = String(e) }
  }
  const verbs = (a: Action) => ('open' in a.does || 'drawer' in a.does ? 'ouvrir' : 'activate' in a.does ? 'afficher' : 'lancer')
  const doing = (a: Action & { rank: number }): Result => ({ id: a.id, name: a.name, detail: a.detail, icon: a.icon, tone: a.group, run: act(a), verb: verbs(a), rank: a.rank })
  const line = (p: Place): Result => ({ id: `p${p.id ?? key(p)}`, name: p.name, run: go(p), icon: 'travel', tone: 'monde', verb: 'copier le trajet',
    detail: [p.kind, p.zone !== p.name && p.zone, elsewhere(p) && `à utiliser dans ${elsewhere(p)}`].filter(Boolean).join(', ') })
  const advise = (s: Step): Result => {
    const { name, count, line, value } = show(s)
    return { id: `s${s.kind}`, name: `${name} ${count}`.trim(), detail: line, value, sign: doneIn[s.kind] as IconName, icon: doneIn[s.kind] as IconName, tone: placeOf(doneIn[s.kind])!.group.id, pic: s.item.icon, verb: 'ouvrir', run: async () => { await doStep(s); await leave('opened') } }
  }
  const drops = new Map(loot)
  const grown = new Map(resources.map((r) => [r.id, r]))
  let results = $derived.by<Result[]>(() => {
    const words = fold(query).split(' ').filter(Boolean)
    // Rien de tapé : ses propres lieux et ses favoris, prêts à copier, puis quoi faire s'il reste de la place.
    if (!words.length) return [...usual.map(line), ...(stay ? [] : steps.slice(0, Math.max(0, Math.min(3, MOST - usual.length))).map(advise))]
    const has = (name: string) => { const f = fold(name); return words.every((w) => f.includes(w)) }
    const known = new Set(items.map((i) => i.id))
    // « ortie » cherche une plante, pas toutes les sorties : un milieu de mot ne compte que faute de mieux.
    const starts = (name: string) => { const f = ` ${fold(name)}`; return words.every((w) => f.includes(` ${w}`)) }
    const near = search(query, '', 4 * EACH)
    const places = [...mine.filter((p) => has(p.name)), ...near.filter((p) => !items.length || starts(p.name))].slice(0, EACH)
    const start = words.join(' ')
    /** Les noms qui commencent comme la recherche d'abord, quelle que soit leur sorte. */
    const far = (r: Result) => { if (r.rank !== undefined) return r.rank; const f = fold(r.name); return f === start ? 0 : f.startsWith(start) ? 1 : has(r.name) ? 2 : 3 }
    return [
      ...actions(query, app, round).map(doing),
      ...items.slice(0, EACH).map((i): Result => {
        const crop = grown.get(i.id)
        const where = crop ? gather(crop) : drops.has(i.id) ? goTo('loot', String(i.id)) : undefined
        return { id: `i${i.id}`, name: i.name, detail: `${i.kind}, niv. ${i.level}`, run: goTo('craft', String(i.id)), icon: 'craft', tone: 'kamas', item: i.id, pic: i.icon, priced: true, verb: 'ouvrir', where, whereVerb: crop ? 'copier le trajet' : 'où trouver' }
      }),
      ...places.map(line),
      ...dungeons.filter((d) => has([d.name, ...d.bosses.map((b) => b.name)].join(' '))).slice(0, EACH)
        .map((d): Result => ({ id: `d${d.name}`, name: d.name, detail: `Donjon, niv. ${d.level}`, run: goTo('dungeons', d.name), verb: 'ouvrir', icon: 'dungeons', tone: 'aventure', item: d.keys[0]?.[0] })),
      ...quests.filter((q) => has(q[1])).slice(0, EACH)
        .map((q): Result => ({ id: `q${q[0]}`, name: q[1], detail: `Quête, niv. ${q[2]}`, run: goTo('quests', String(q[0])), verb: 'ouvrir', icon: 'quests', tone: 'monde' })),
      // Objets qui ne se vendent pas : seulement où les trouver.
      ...loot.filter((i) => !known.has(i[0]) && !grown.has(i[0]) && has(i[1])).slice(0, items.length ? 2 : EACH)
        .map((i): Result => ({ id: `l${i[0]}`, name: i[1], detail: "Butin : où l'obtenir", run: goTo('loot', String(i[0])), verb: 'ouvrir', icon: 'loot', tone: 'monde', item: i[0] })),
    ].sort((a, b) => far(a) - far(b))
  })
  let shown = $derived(whole ? results : results.slice(0, MOST))
  let details = $state.raw(new Map<number, Detail>())
  $effect(() => {
    const wanted = [...new Set(shown.flatMap((r) => r.item ?? []))]
    if (!wanted.length) return
    void backend.invoke<Detail[]>('search_details', { items: wanted }).then((l) => (details = new Map([...untrack(() => details), ...(l ?? []).map((d) => [d.id, d] as const)])))
  })
  function keys(e: KeyboardEvent) {
    // Fermée sans rien choisir : la recherche flottante rend la main à la fenêtre d'avant, quelle qu'elle soit.
    if (e.key === 'Escape') { e.stopPropagation(); void leave(stay ? 'game' : 'before'); return }
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    if (step && results.length) {
      e.preventDefault()
      // Descendre sous la dernière ligne montre la suite.
      if (step > 0 && at === shown.length - 1 && shown.length < results.length) whole = true
      const n = whole ? results.length : shown.length
      at = at < 0 ? (step > 0 ? 0 : n - 1) : (at + step + n) % n
      void tick().then(() => document.getElementById(`result-${at}`)?.scrollIntoView?.({ block: 'nearest' }))
    }
    if (e.key === 'Enter' && !e.repeat) void enter(e.ctrlKey)
  }
  const enter = (where: boolean) => once(async () => {
    await asked
    const chosen = results[at]
    await (where ? (chosen?.where ?? chosen?.run) : chosen?.run)?.()
  })
  /** Tapé ou cliqué deux fois, un choix ne part qu'une fois. */
  let busy = false
  async function once(run: () => Promise<unknown>) {
    if (busy) return
    busy = true
    try { await run() } finally { busy = false }
  }
</script>

<!-- svelte-ignore a11y_autofocus -->
<input type="search" autofocus data-first bind:this={field} bind:value={query} onkeydown={keys} autocomplete="off" spellcheck="false" aria-label="Chercher partout" placeholder="Objet, lieu, personnage, minuteur 10"
  aria-controls="results" aria-activedescendant={at >= 0 && results.length ? `result-${at}` : undefined} />
{#if !query.trim()}
  <div class="quick" role="group" aria-label="Actions">
    {#each quick(app, round) as a (a.id)}<button data-group={a.group} aria-label={a.name} title={a.name} onclick={() => once(act(a))}><Icon name={a.icon} /><span class="cut">{a.short ?? a.name}</span></button>{/each}
  </div>
{/if}
<div id="results" role="listbox" aria-label="Résultats">
  {#each shown as r, i (r.id)}
    {let found = $derived(r.item ? details.get(r.item) : undefined)}
    {let best = $derived(gains(found?.profit, found?.crush)[0])}
    {let price = $derived(r.priced ? (found?.market ?? found?.average ?? null) : null)}
    <div class={['line', { on: i === at }]} data-group={r.tone}>
      <button id={`result-${i}`} role="option" tabindex="-1" aria-selected={i === at} class="hit" onclick={() => once(r.run)} onpointermove={() => (at = i)}>
        <span class="tile"><ItemPic icon={found?.icon ?? r.pic ?? null} size={34} fallback={r.icon} /></span>
        <span class="grow"><span class="cut">{r.name}</span><span class="about">{#if r.sign}<Icon name={r.sign} />{/if}<span class="mut cut" title={r.detail}>{r.detail}</span></span></span>
        {#if r.value}<span class="worth"><b class="num good">{r.value}</b></span>{/if}
        {#if price !== null}<span class="worth"><b class="num">{found!.market === null ? '≈ ' : ''}{kamas(price)}</b><span class="facts">
          {#if found!.stock}<span class="fact num" title="En stock"><Icon name="stock" /><span class="sr">en stock </span>{kamas(found!.stock)}</span>{/if}
          {#if best}<span class={['fact num', { good: best.gain > 0 }]} title={`Fabrique et ${best.name.toLowerCase()}`}><Icon name={best.icon} /><span class="sr">{best.name} </span>{signed(best.gain)}</span>{/if}</span></span>{/if}
      </button>
      {#if r.where}<button class="where" tabindex="-1" aria-label={r.whereVerb === 'où trouver' ? `Où trouver ${r.name}` : `Copier le trajet : ${r.name}`} title={r.whereVerb === 'où trouver' ? 'Où le trouver (Ctrl + Entrée)' : 'Copier le trajet et voir le circuit (Ctrl + Entrée)'} onclick={() => once(r.where!)}><Icon name="loot" /></button>{/if}
    </div>
  {/each}
</div>
{#if results.length > shown.length}<button class="more" tabindex="-1" onclick={() => { whole = true; field.focus() }}>Voir plus</button>{/if}
{#if query.trim() && !results.length}<p class="empty"><b>Rien trouvé</b></p>{/if}
{#if trouble}<p class="warn" role="alert">{trouble}</p>{/if}
{#if !stay}<p class="keys mut">
  {#if results[at]}<span><kbd>Entrée</kbd> {results[at].verb}</span>{#if results[at].where}<span><kbd>Ctrl + Entrée</kbd> {results[at].whereVerb}</span>{/if}
  {:else if !query.trim()}{#if results.length}<span><kbd>↓</kbd> choisir</span>{/if}<span><kbd>Tab</kbd> actions</span>{/if}</p>{/if}
{#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}

<style>
  #results { margin-top: 6px; }
  .line { display: flex; align-items: stretch; animation: come .14s ease-out backwards; }
  .hit { flex: 1; display: flex; align-items: center; gap: 10px; min-height: var(--two); padding: 5px 8px; line-height: 1.25; }
  .on { background: var(--lift); box-shadow: inset 3px 0 var(--h); }
  .tile { flex: none; width: 38px; height: 38px; display: grid; place-items: center; background: var(--field); color: var(--h); }
  .tile :global(.pic) { color: inherit; }
  .tile :global(.ic) { opacity: 1; }
  .tile :global(img) { animation: come .16s ease-out; }
  .worth { display: grid; justify-items: end; font-size: 13px; color: var(--mut); white-space: nowrap; }
  .worth b { font-size: 16px; font-weight: 600; color: var(--ink); }
  .good, .worth .good { color: var(--h); }
  .about { display: flex; align-items: center; gap: 6px; }
  .about :global(.ic) { width: 14px; height: 14px; color: var(--h); }
  .where { flex: none; width: 36px; display: grid; place-items: center; color: var(--mut); }
  .where:hover { color: var(--h); }
  .facts { display: flex; gap: 12px; }
  .fact { display: flex; align-items: center; gap: 4px; }
  .fact :global(.ic) { width: 14px; height: 14px; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  .quick { display: grid; grid-template-columns: repeat(auto-fill, minmax(84px, 1fr)); gap: 2px; margin-top: 8px; }
  .quick button { display: grid; justify-items: center; gap: 4px; padding: 10px 4px 7px; background: var(--field); font-size: 13px; transition: background .12s; }
  .quick button:hover, .quick button:focus-visible { background: var(--lift); }
  .quick .cut { max-width: 100%; }
  .quick :global(.ic) { width: 22px; height: 22px; color: var(--h); }
  .keys { display: flex; gap: 18px; min-height: 22px; margin: 10px 2px 0; }
  kbd { padding: 1px 6px; font: inherit; color: var(--ink); background: var(--field); border-radius: 3px; }
  @keyframes come { from { opacity: 0; transform: translateY(-4px); } }
</style>
