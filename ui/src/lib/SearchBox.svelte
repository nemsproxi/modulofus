<script lang="ts">
  import { untrack } from 'svelte'
  import { backend, type ModuleId } from '../api'
  import loot from '../data/butin.json'
  import quests from '../data/quetes.json'
  import { dungeons } from './dungeons'
  import { resources } from './harvest'
  import type { Item } from '../workshop'
  import { copy, toast } from './CopyName.svelte'
  import { kamas } from './format'
  import Icon from './Icon.svelte'
  import type { IconName } from './icons'
  import type { Desk } from './desk'
  import { placeOf } from './modules'
  import { changes, onTarget } from './live.svelte'
  import { byKey, command, elsewhere, fold, key, MINE, search, type Place } from './world'

  /** `leave` : ce que fait la fenêtre une fois un résultat choisi. `stay` : les quêtes s'ouvrent dans cette même fenêtre. */
  let { leave: done, stay = false }: { leave: (game: boolean) => Promise<unknown>; stay?: boolean } = $props()
  type Tone = 'kamas' | 'monde' | 'aventure'
  interface Result {
    id: string; name: string; detail: string; icon: IconName; tone: Tone; run: () => Promise<unknown>
    /** Objet dont montrer l'image, et le prix si c'est lui le résultat. */
    item?: number; priced?: boolean
    /** Où trouver cet objet. */
    where?: () => Promise<unknown>
  }
  interface Detail { id: number; icon: number; market: number | null; average: number | null; craft: number | null }  const live = changes()
  const EACH = 6
  let query = $state('')
  let items = $state.raw<Item[]>([])
  let mine = $state.raw<Place[]>([])
  let usual = $state.raw<Place[]>([])
  /** -1 : rien de choisi, Entrée ne fait rien. */
  let at = $state(-1)
  let field: HTMLInputElement

  $effect(() => {
    void live.count
    void backend.invoke<Desk>('desk_get').then((d) => {
      mine = (d?.places ?? []).map((p) => ({ ...p, kind: MINE, zone: '', world: '', level: 0 }))
      usual = [...mine, ...(d?.favorites ?? []).flatMap((k) => byKey.get(k) ?? [])]
    })
  })
  $effect(() => {
    const text = query
    at = text.trim() ? 0 : -1
    if (!text.trim()) { items = []; return }
    void backend.invoke<Item[]>('craft_search', { text, craftable: false }).then((r) => { if (text === query) items = r ?? [] })
  })
  onTarget(() => { query = ''; field.focus() })

  const goTo = (id: ModuleId, target: string) => async () => {
    await backend.invoke('open_on', { id, target })
    // Une quête s'ouvre dans cette même fenêtre.
    if (!stay || placeOf(id)?.pane.id !== 'search') await leave(false)
  }
  async function leave(game = true) {
    query = ''
    await done(game)
  }
  const go = (p: Place) => async () => {
    await copy(command(p), elsewhere(p) && `, à utiliser une fois dans ${elsewhere(p)}`)
    await leave()
  }
  const line = (p: Place): Result => ({ id: `p${p.id ?? key(p)}`, name: p.name, run: go(p), icon: 'travel', tone: 'monde',
    detail: ['Copier le trajet', p.kind, p.zone !== p.name && p.zone, elsewhere(p) && `à utiliser dans ${elsewhere(p)}`].filter(Boolean).join(', ') })
  const drops = new Map((loot.items as [number, string][]).map(([id, name]) => [id, name]))
  const grown = new Map(resources.map((r) => [r.id, r]))
  let results = $derived.by<Result[]>(() => {
    const words = fold(query).split(' ').filter(Boolean)
    // Rien de tapé : ses propres lieux et ses favoris, prêts à copier.
    if (!words.length) return usual.map(line)
    const has = (name: string) => { const f = fold(name); return words.every((w) => f.includes(w)) }
    const known = new Set(items.map((i) => i.id))
    // « ortie » cherche une plante, pas toutes les sorties : un milieu de mot ne compte que faute de mieux.
    const starts = (name: string) => { const f = ` ${fold(name)}`; return words.every((w) => f.includes(` ${w}`)) }
    const near = search(query, '', 4 * EACH)
    const places = [...mine.filter((p) => has(p.name)), ...near.filter((p) => !items.length || starts(p.name))].slice(0, EACH)
    const start = words.join(' ')
    /** Les noms qui commencent comme la recherche d'abord, quelle que soit leur sorte. */
    const far = (r: Result) => { const f = fold(r.name); return f === start ? 0 : f.startsWith(start) ? 1 : has(r.name) ? 2 : 3 }
    return [
      ...items.slice(0, EACH).map((i): Result => {
        const crop = grown.get(i.id)
        const where = crop ? goTo('harvest', crop.name) : drops.has(i.id) ? goTo('loot', String(i.id)) : undefined
        return { id: `i${i.id}`, name: i.name, detail: `${i.kind}, niv. ${i.level}`, run: goTo('craft', String(i.id)), icon: 'craft', tone: 'kamas', item: i.id, priced: true, where }
      }),
      ...places.map(line),
      ...dungeons.filter((d) => has([d.name, ...d.bosses.map((b) => b.name)].join(' '))).slice(0, EACH)
        .map((d): Result => ({ id: `d${d.name}`, name: d.name, detail: `Donjon, niv. ${d.level}, ${d.bosses.map((b) => b.name).join(', ')}`, run: goTo('dungeons', d.name), icon: 'dungeons', tone: 'aventure', item: d.keys[0]?.[0] })),
      ...(quests.quests as unknown as [number, string, number][]).filter((q) => has(q[1])).slice(0, EACH)
        .map((q): Result => ({ id: `q${q[0]}`, name: q[1], detail: `Quête, niv. ${q[2]}`, run: goTo('quests', String(q[0])), icon: 'quests', tone: 'monde' })),
      // Objets qui ne se vendent pas : seulement où les trouver.
      ...(loot.items as [number, string][]).filter((i) => !known.has(i[0]) && !grown.has(i[0]) && has(i[1])).slice(0, items.length ? 2 : EACH)
        .map((i): Result => ({ id: `l${i[0]}`, name: i[1], detail: "Butin : où l'obtenir", run: goTo('loot', String(i[0])), icon: 'loot', tone: 'monde', item: i[0] })),
    ].sort((a, b) => far(a) - far(b))
  })
  let details = $state.raw(new Map<number, Detail>())
  $effect(() => {
    const wanted = [...new Set(results.flatMap((r) => r.item ?? []))]
    if (!wanted.length) return
    void backend.invoke<Detail[]>('search_details', { items: wanted }).then((l) => (details = new Map([...untrack(() => details), ...(l ?? []).map((d) => [d.id, d] as const)])))
  })
  const image = (r: Result) => (r.item && details.get(r.item)?.icon ? `https://api.dofusdu.de/dofus3/v1/img/item/${details.get(r.item)!.icon}-64.png` : null)
  /** Images introuvables ou hors ligne : le dessin reste. */
  let broken = $state<string[]>([])
  function keys(e: KeyboardEvent) {
    // Fermée sans rien choisir : la recherche flottante rend la main à la fenêtre d'avant, quelle qu'elle soit.
    if (e.key === 'Escape') { e.stopPropagation(); void leave(stay); return }
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    if (step && results.length) {
      e.preventDefault()
      at = at < 0 ? (step > 0 ? 0 : results.length - 1) : (at + step + results.length) % results.length
      document.getElementById(`result-${at}`)?.scrollIntoView?.({ block: 'nearest' })
    }
    if (e.key === 'Enter') void (e.ctrlKey ? (results[at]?.where ?? results[at]?.run) : results[at]?.run)?.()
  }
</script>

<!-- svelte-ignore a11y_autofocus -->
<input type="search" autofocus data-first bind:this={field} bind:value={query} onkeydown={keys} autocomplete="off" spellcheck="false" aria-label="Chercher partout" placeholder="Objet, lieu, PNJ, donjon, quête"
  aria-controls="results" aria-activedescendant={at >= 0 && results.length ? `result-${at}` : undefined} />
<div id="results" role="listbox" aria-label="Résultats">
  {#each results as r, i (r.id)}
    {let found = $derived(r.item ? details.get(r.item) : undefined)}
    {let src = $derived(image(r))}
    {let price = $derived(r.priced ? (found?.market ?? found?.average ?? null) : null)}
    <div class={['line', { on: i === at }]} data-group={r.tone}>
      <button id={`result-${i}`} role="option" tabindex="-1" aria-selected={i === at} class="hit" onclick={r.run} onpointermove={() => (at = i)}>
        <span class="tile">{#if src && !broken.includes(src)}<img {src} alt="" width="34" height="34" onerror={() => (broken = [...broken, src!])} />{:else}<Icon name={r.icon} />{/if}</span>
        <span class="grow">{r.name}<br /><span class="mut">{r.detail}</span></span>
        {#if price !== null}<span class="worth"><b class="num">{found!.market === null ? '≈ ' : ''}{kamas(price)}</b>{#if found!.craft !== null}<br /><span class={['num', { good: found!.craft < price }]}>craft {kamas(found!.craft)}</span>{/if}</span>{/if}
      </button>
      {#if r.where}<button class="where" tabindex="-1" aria-label={`Où trouver ${r.name}`} title="Où le trouver (Ctrl + Entrée)" onclick={r.where}><Icon name="loot" /></button>{/if}
    </div>
  {/each}
</div>
{#if query.trim() && !results.length}<p class="mut none">Rien trouvé</p>
{:else if !query.trim() && !usual.length}<p class="mut none">Tes lieux et tes favoris s'afficheront ici.</p>{/if}
{#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}

<style>
  #results { margin-top: 6px; }
  .line { display: flex; align-items: stretch; animation: come .14s ease-out backwards; }
  .hit { flex: 1; display: flex; align-items: center; gap: 10px; min-height: 48px; padding: 5px 8px; line-height: 1.25; }
  .on { background: var(--lift); box-shadow: inset 3px 0 var(--h); }
  .tile { flex: none; width: 38px; height: 38px; display: grid; place-items: center; background: var(--field); color: var(--h); }
  .tile img { display: block; object-fit: contain; animation: come .16s ease-out; }
  .worth { text-align: right; font-size: 13px; color: var(--mut); white-space: nowrap; }
  .worth b { font-size: 15px; font-weight: 600; color: var(--ink); }
  .good { color: var(--h); }
  .where { flex: none; width: 36px; display: grid; place-items: center; color: var(--mut); }
  .where:hover { color: var(--h); }
  .none { margin: 8px 2px; }
  @keyframes come { from { opacity: 0; transform: translateY(-4px); } }
</style>
