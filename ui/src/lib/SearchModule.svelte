<script lang="ts">
  import { backend, type AppState, type ModuleId } from '../api'
  import loot from '../data/butin.json'
  import quests from '../data/quetes.json'
  import { dungeons } from './dungeons'
  import { resources } from './harvest'
  import type { Item } from '../workshop'
  import { copy, toast } from './CopyName.svelte'
  import type { Desk } from './desk'
  import Frame from './Frame.svelte'
  import { placeOf } from './modules'
  import { changes, onTarget } from './live.svelte'
  import { byKey, command, elsewhere, fold, key, MINE, search, type Place } from './world'

  let { state: app }: { state: AppState } = $props()
  interface Result { id: string; name: string; detail: string; run: () => Promise<unknown> }
  const live = changes()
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
    if (placeOf(id)?.pane.id !== 'search') await leave(false)
  }
  async function leave(game = true) {
    query = ''
    await backend.invoke('hide_window')
    if (game) await backend.invoke('back_to_game')
  }
  const go = (p: Place) => async () => {
    await copy(command(p), elsewhere(p) && `, à utiliser une fois dans ${elsewhere(p)}`)
    await leave()
  }
  const line = (p: Place): Result => ({ id: `p${p.id ?? key(p)}`, name: p.name, run: go(p),
    detail: ['Copier le trajet', p.kind, p.zone !== p.name && p.zone, elsewhere(p) && `à utiliser dans ${elsewhere(p)}`].filter(Boolean).join(', ') })
  let results = $derived.by<Result[]>(() => {
    const words = fold(query).split(' ').filter(Boolean)
    // Rien de tapé : ses propres lieux et ses favoris, prêts à copier.
    if (!words.length) return usual.map(line)
    const has = (name: string) => { const f = fold(name); return words.every((w) => f.includes(w)) }
    const places = [...mine.filter((p) => has(p.name)), ...search(query, '', EACH)].slice(0, EACH)
    return [
      ...places.map(line),
      ...items.slice(0, EACH).map((i) => ({ id: `i${i.id}`, name: i.name, detail: `Prix & craft, ${i.kind}, niv. ${i.level}`, run: goTo('craft', String(i.id)) })),
      ...(loot.items as [number, string][]).filter((i) => has(i[1])).slice(0, EACH)
        .map((i) => ({ id: `l${i[0]}`, name: i[1], detail: "Butin : où l'obtenir", run: goTo('loot', String(i[0])) })),
      ...resources.filter((r) => has(r.name)).slice(0, EACH)
        .map((r) => ({ id: `h${r.id}`, name: r.name, detail: `Récolte, ${r.job} niv. ${r.level}`, run: goTo('harvest', r.name) })),
      ...dungeons.filter((d) => has([d.name, ...d.bosses.map((b) => b.name)].join(' '))).slice(0, EACH)
        .map((d) => ({ id: `d${d.name}`, name: d.name, detail: `Donjon, niv. ${d.level}, ${d.bosses.map((b) => b.name).join(', ')}`, run: goTo('dungeons', d.name) })),
      ...(quests.quests as unknown as [number, string, number][]).filter((q) => has(q[1])).slice(0, EACH)
        .map((q) => ({ id: `q${q[0]}`, name: q[1], detail: `Quête, niv. ${q[2]}`, run: goTo('quests', String(q[0])) })),
    ]
  })
  function keys(e: KeyboardEvent) {
    if (e.key === 'Escape') { void leave(); return }
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    if (step && results.length) {
      e.preventDefault()
      at = at < 0 ? (step > 0 ? 0 : results.length - 1) : (at + step + results.length) % results.length
      document.getElementById(`result-${at}`)?.scrollIntoView?.({ block: 'nearest' })
    }
    if (e.key === 'Enter') void results[at]?.run()
  }
</script>

<Frame title="Recherche" state={app} pinned={app.settings.panels.search.pinned}>
  <!-- svelte-ignore a11y_autofocus -->
  <input type="search" autofocus data-first bind:this={field} bind:value={query} onkeydown={keys} autocomplete="off" aria-label="Chercher partout" placeholder="Lieu, PNJ, objet, donjon, quête"
    aria-controls="results" aria-activedescendant={at >= 0 && results.length ? `result-${at}` : undefined} />
  <div id="results" role="listbox" aria-label="Résultats">
    {#each results as r, i (r.id)}
      <button id={`result-${i}`} role="option" tabindex="-1" aria-selected={i === at} class="row" onclick={r.run}>
        <span class="grow">{r.name}<br /><span class="mut">{r.detail}</span></span></button>
    {/each}
  </div>
  {#if query.trim() && !results.length}<p class="mut">Rien trouvé</p>
  {:else if !query.trim()}<p class="mut">Entrée copie un trajet et te rend la main au jeu, ou ouvre la fiche. Choisis un raccourci dans les réglages pour ouvrir cette barre en jouant.{usual.length ? '' : ' Tes lieux et tes favoris s\'afficheront ici.'}</p>{/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  [role='option'] { width: 100%; padding: 4px 6px; }
  [aria-selected='true'] { background: var(--field); box-shadow: inset 3px 0 var(--ac); }
</style>
